use std::collections::{BTreeSet, HashMap, HashSet};

use integration_confluence::{ConfluenceReadRestrictions, ConfluenceUser};
use laravel::db;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub id: u64,
    pub name: String,
}

#[derive(db::FromRow)]
struct MemberRow {
    id: i64,
    name: String,
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

/// Who may read an imported page. Names Confluence lists but this organization does not know are
/// left out and reported, so a gap can only make a page more private.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageReaders {
    pub is_restricted: bool,
    /// Confluence did not say who may read the page, so nobody but the importer gets it.
    pub is_unknown: bool,
    pub user_ids: Vec<u64>,
    pub group_ids: Vec<u64>,
    pub unmatched: BTreeSet<String>,
}

/// Matches Confluence people and groups to members of one organization, remembering each answer.
pub struct PeopleDirectory {
    organization_id: u64,
    exact: HashMap<String, Option<Member>>,
    likely: HashMap<String, Option<Member>>,
    groups: HashMap<String, Option<(u64, HashSet<u64>)>>,
}

impl PeopleDirectory {
    pub fn new(organization_id: u64) -> Self {
        Self {
            organization_id,
            exact: HashMap::new(),
            likely: HashMap::new(),
            groups: HashMap::new(),
        }
    }

    /// Same email address, or same username in the directory this organization signs in with.
    pub async fn exact_member(&mut self, user: &ConfluenceUser) -> laravel::Result<Option<Member>> {
        let email = clean(user.email.as_deref());
        let username = clean(user.username.as_deref());
        if email.is_none() && username.is_none() {
            return Ok(None);
        }
        let key = format!(
            "{}\n{}",
            email.as_deref().unwrap_or(""),
            username.as_deref().unwrap_or("")
        );
        if let Some(found) = self.exact.get(&key) {
            return Ok(found.clone());
        }
        let org = self.organization_id as i64;
        let rows = db::query!(
            "SELECT u.id, u.name FROM users u
             JOIN organization_members m ON m.user_id = u.id AND m.organization_id = {org}
             WHERE u.auth_source <> 'agent' AND (
                 lower(u.email) = lower({email}::text)
                 OR EXISTS (
                     SELECT 1 FROM external_identities e
                     WHERE e.organization_id = {org} AND e.user_id = u.id
                       AND lower(e.external_username) = lower({username}::text)
                 )
             )
             ORDER BY u.id LIMIT 2"
        )
        .select_as::<MemberRow>()
        .await?;
        let member = single(rows);
        self.exact.insert(key, member.clone());
        Ok(member)
    }

    /// Exact match, else the only member whose email starts with the username. Good enough to credit
    /// an author, never to grant access.
    pub async fn likely_member(&mut self, user: &ConfluenceUser) -> laravel::Result<Option<Member>> {
        if let Some(member) = self.exact_member(user).await? {
            return Ok(Some(member));
        }
        let Some(username) = clean(user.username.as_deref()) else {
            return Ok(None);
        };
        if let Some(found) = self.likely.get(&username) {
            return Ok(found.clone());
        }
        let org = self.organization_id as i64;
        let rows = db::query!(
            "SELECT u.id, u.name FROM users u
             JOIN organization_members m ON m.user_id = u.id AND m.organization_id = {org}
             WHERE u.auth_source <> 'agent' AND lower(split_part(u.email, '@', 1)) = lower({username})
             ORDER BY u.id LIMIT 2"
        )
        .select_as::<MemberRow>()
        .await?;
        let member = single(rows);
        self.likely.insert(username, member.clone());
        Ok(member)
    }

    async fn group(&mut self, name: &str) -> laravel::Result<Option<(u64, HashSet<u64>)>> {
        let key = name.trim().to_lowercase();
        if let Some(found) = self.groups.get(&key) {
            return Ok(found.clone());
        }
        let org = self.organization_id as i64;
        let rows = db::query!(
            "SELECT id FROM groups
             WHERE organization_id = {org} AND (lower(name) = {key} OR lower(slug) = {key})
             ORDER BY id LIMIT 2"
        )
        .select_as::<IdRow>()
        .await?;
        let found = match rows.as_slice() {
            [only] => {
                let group_id = only.id;
                let members = db::query!("SELECT user_id AS id FROM group_members WHERE group_id = {group_id}")
                    .select_as::<IdRow>()
                    .await?
                    .into_iter()
                    .map(|r| r.id as u64)
                    .collect();
                Some((group_id as u64, members))
            }
            _ => None,
        };
        self.groups.insert(key, found.clone());
        Ok(found)
    }

    /// Combines the restrictions of a page with those of its ancestors: a reader must be allowed at
    /// every level. `None` stands for a level Confluence would not show.
    pub async fn readers(&mut self, levels: &[Option<ConfluenceReadRestrictions>]) -> laravel::Result<PageReaders> {
        let mut resolved: Vec<LevelReaders> = Vec::new();
        let mut readers = PageReaders::default();
        for level in levels {
            let Some(level) = level else {
                readers.is_restricted = true;
                readers.is_unknown = true;
                continue;
            };
            if !level.is_restricted() {
                continue;
            }
            readers.is_restricted = true;
            let mut current = LevelReaders::default();
            for user in &level.users {
                match self.exact_member(user).await? {
                    Some(member) => {
                        current.users.insert(member.id);
                    }
                    None => {
                        readers.unmatched.insert(user.label());
                    }
                }
            }
            for name in &level.groups {
                match self.group(name).await? {
                    Some((id, members)) => {
                        current.groups.insert(id, members);
                    }
                    None => {
                        readers.unmatched.insert(name.clone());
                    }
                }
            }
            resolved.push(current);
        }
        if !readers.is_unknown {
            (readers.user_ids, readers.group_ids) = intersect_levels(&resolved);
        }
        Ok(readers)
    }
}

#[derive(Clone, Debug, Default)]
struct LevelReaders {
    users: HashSet<u64>,
    groups: HashMap<u64, HashSet<u64>>,
}

impl LevelReaders {
    fn allows(&self, user_id: u64) -> bool {
        self.users.contains(&user_id) || self.groups.values().any(|members| members.contains(&user_id))
    }
}

fn intersect_levels(levels: &[LevelReaders]) -> (Vec<u64>, Vec<u64>) {
    let Some(first) = levels.first() else {
        return (Vec::new(), Vec::new());
    };
    let mut groups: Vec<u64> = first
        .groups
        .keys()
        .copied()
        .filter(|id| levels.iter().all(|l| l.groups.contains_key(id)))
        .collect();
    let candidates: HashSet<u64> = levels
        .iter()
        .flat_map(|l| l.users.iter().chain(l.groups.values().flatten()))
        .copied()
        .collect();
    let mut users: Vec<u64> = candidates
        .into_iter()
        .filter(|id| levels.iter().all(|l| l.allows(*id)))
        // Members of a group that keeps access as a whole need no grant of their own.
        .filter(|id| {
            levels.iter().any(|l| l.users.contains(id))
                || !groups
                    .iter()
                    .any(|g| first.groups.get(g).is_some_and(|members| members.contains(id)))
        })
        .collect();
    groups.sort_unstable();
    users.sort_unstable();
    (users, groups)
}

fn single(rows: Vec<MemberRow>) -> Option<Member> {
    match <[MemberRow; 1]>::try_from(rows) {
        Ok([row]) => Some(Member {
            id: row.id as u64,
            name: row.name,
        }),
        Err(_) => None,
    }
}

fn clean(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(users: &[u64], groups: &[(u64, &[u64])]) -> LevelReaders {
        LevelReaders {
            users: users.iter().copied().collect(),
            groups: groups
                .iter()
                .map(|(id, members)| (*id, members.iter().copied().collect()))
                .collect(),
        }
    }

    #[test]
    fn readers_must_be_allowed_at_every_level() {
        let page = level(&[1, 2], &[]);
        let parent = level(&[2, 3], &[]);
        assert_eq!(intersect_levels(&[page, parent]), (vec![2], vec![]));
    }

    #[test]
    fn a_group_survives_only_when_every_level_lists_it() {
        let page = level(&[1], &[(9, &[1, 2, 3])]);
        assert_eq!(intersect_levels(std::slice::from_ref(&page)), (vec![1], vec![9]));

        let parent = level(&[2], &[]);
        assert_eq!(intersect_levels(&[page, parent]), (vec![2], vec![]));
    }
}
