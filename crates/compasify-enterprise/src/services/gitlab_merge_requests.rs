use std::collections::{HashMap, HashSet};

use integration_gitlab::{GitLabMergeRequestDetail, GitLabReviewer};
use laravel::db;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};

use crate::models::{GitLabRepoMapping, Issue, Project, User};
use crate::services::issue_security::IssueSecurityService;

/// Reviewer states that hand the merge request back to its author.
const ANSWERED: [&str; 3] = ["approved", "reviewed", "requested_changes"];

#[derive(Debug, Clone, Serialize)]
pub struct OpenMergeRequest {
    pub id: u64,
    pub project_id: u64,
    pub iid: u64,
    pub title: String,
    pub draft: bool,
    pub repo_name: String,
    pub source_branch: String,
    pub target_branch: String,
    pub url: String,
    pub author_username: Option<String>,
    pub last_activity_at: Timestamp,
    #[serde(skip)]
    reviewers: Vec<GitLabReviewer>,
    #[serde(skip)]
    instance_id: u64,
}

#[derive(Serialize)]
pub struct ReviewRequest {
    #[serde(flatten)]
    pub merge_request: OpenMergeRequest,
    pub issue_keys: Vec<String>,
}

pub(super) struct Snapshot<'a> {
    pub repo_path: &'a str,
    pub iid: u64,
    pub title: &'a str,
    pub state: &'a str,
    pub draft: bool,
    pub source_branch: &'a str,
    pub target_branch: &'a str,
    pub web_url: &'a str,
    pub author_username: Option<&'a str>,
    /// `None` keeps the reviewers already known.
    pub reviewers: Option<Vec<GitLabReviewer>>,
    pub last_activity_at: Option<Timestamp>,
}

impl<'a> Snapshot<'a> {
    pub(super) fn from_detail(repo_path: &'a str, mr: &'a GitLabMergeRequestDetail) -> Self {
        Self {
            repo_path,
            iid: mr.iid,
            title: &mr.title,
            state: &mr.state,
            draft: mr.draft,
            source_branch: &mr.source_branch,
            target_branch: &mr.target_branch,
            web_url: &mr.web_url,
            author_username: Some(mr.author_username.as_str()).filter(|name| !name.is_empty()),
            reviewers: Some(mr.reviewers.clone()),
            last_activity_at: mr.updated_at.parse().ok(),
        }
    }
}

/// Reads the reviewers of a merge request event. GitLab leaves the list out when nobody is asked to review.
pub(super) fn reviewers_in_event(payload: &Value) -> Option<Vec<GitLabReviewer>> {
    if let Some(list) = payload.get("reviewers").and_then(Value::as_array) {
        return Some(list.iter().filter_map(GitLabReviewer::from_json).collect());
    }
    let has_unlisted = payload
        .pointer("/object_attributes/reviewer_ids")
        .and_then(Value::as_array)
        .is_some_and(|ids| !ids.is_empty());
    (!has_unlisted).then(Vec::new)
}

pub(super) async fn remember(mapping_id: u64, organization_id: u64, mr: Snapshot<'_>) -> laravel::Result<()> {
    let mapping_id = mapping_id as i64;
    let organization_id = organization_id as i64;
    let iid = mr.iid as i64;
    let stored = stored_reviewers(mapping_id, iid).await?;
    let reviewers = match mr.reviewers {
        Some(mut reviewers) => {
            for reviewer in &mut reviewers {
                // Older GitLab versions do not say whether a reviewer has answered, so keep what an earlier event said.
                if reviewer.state.is_none() {
                    reviewer.state = stored
                        .iter()
                        .find(|known| known.is(&reviewer.username))
                        .and_then(|known| known.state.clone());
                }
            }
            reviewers
        }
        None => stored,
    };
    let reviewers = json!(reviewers);
    let now: Timestamp = laravel::now().into();
    let last_activity_at = mr.last_activity_at.unwrap_or(now);
    let Snapshot {
        repo_path,
        title,
        state,
        draft,
        source_branch,
        target_branch,
        web_url,
        author_username,
        ..
    } = mr;
    db::query!(
        "INSERT INTO gitlab_merge_requests
            (organization_id, gitlab_repo_mapping_id, iid, repo_path, title, state, draft, source_branch, target_branch,
             web_url, author_username, reviewers, last_activity_at, created_at, updated_at)
         VALUES ({organization_id}, {mapping_id}, {iid}, {repo_path}, {title}, {state}, {draft}, {source_branch},
             {target_branch}, {web_url}, {author_username}, {reviewers}, {last_activity_at}, {now}, {now})
         ON CONFLICT (gitlab_repo_mapping_id, iid) DO UPDATE SET
            repo_path = EXCLUDED.repo_path,
            title = EXCLUDED.title,
            state = EXCLUDED.state,
            draft = EXCLUDED.draft,
            source_branch = EXCLUDED.source_branch,
            target_branch = EXCLUDED.target_branch,
            web_url = EXCLUDED.web_url,
            author_username = COALESCE(EXCLUDED.author_username, gitlab_merge_requests.author_username),
            reviewers = EXCLUDED.reviewers,
            last_activity_at = EXCLUDED.last_activity_at,
            updated_at = EXCLUDED.updated_at"
    )
    .insert()
    .await?;
    Ok(())
}

/// Records the answer an approval event carries, which GitLab reports through the actor rather than the reviewer list.
pub(super) async fn record_approval(mapping_id: u64, iid: u64, username: &str, approved: bool) -> laravel::Result<()> {
    let (mapping_id, iid) = (mapping_id as i64, iid as i64);
    let mut reviewers = stored_reviewers(mapping_id, iid).await?;
    let Some(reviewer) = reviewers.iter_mut().find(|reviewer| reviewer.is(username)) else {
        return Ok(());
    };
    reviewer.state = Some(if approved { "approved" } else { "unapproved" }.to_owned());
    let reviewers = json!(reviewers);
    db::query!(
        "UPDATE gitlab_merge_requests SET reviewers = {reviewers}
         WHERE gitlab_repo_mapping_id = {mapping_id} AND iid = {iid}"
    )
    .update()
    .await?;
    Ok(())
}

async fn stored_reviewers(mapping_id: i64, iid: i64) -> laravel::Result<Vec<GitLabReviewer>> {
    let row = db::query!(
        "SELECT reviewers FROM gitlab_merge_requests WHERE gitlab_repo_mapping_id = {mapping_id} AND iid = {iid}"
    )
    .select_one()
    .await?;
    let stored = row.map(|row| row.try_get::<Value>("reviewers")).transpose()?;
    Ok(stored
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default())
}

/// Open merge requests waiting for this person's review, in projects they may browse. Drafts come last.
pub async fn awaiting_review_by(
    user: &User,
    organization_id: u64,
    projects: &[Project],
) -> laravel::Result<Vec<ReviewRequest>> {
    let uid = user.id as i64;
    let rows = db::query!(
        "SELECT gitlab_instance_id, lower(gitlab_username) AS username FROM gitlab_user_links
         WHERE user_id = {uid} AND gitlab_username IS NOT NULL"
    )
    .select()
    .await?;
    let mut usernames: HashSet<(u64, String)> = HashSet::new();
    for row in &rows {
        usernames.insert((
            row.try_get::<i64>("gitlab_instance_id")? as u64,
            row.try_get::<String>("username")?,
        ));
    }

    let mut seen = HashSet::new();
    let mut waiting: Vec<OpenMergeRequest> = open_merge_requests(organization_id)
        .await?
        .into_iter()
        .filter(|mr| projects.iter().any(|project| project.id == mr.project_id))
        .filter(|mr| {
            mr.reviewers.iter().any(|reviewer| {
                let is_user = usernames.contains(&(mr.instance_id, reviewer.username.to_lowercase()))
                    || reviewer
                        .email
                        .as_deref()
                        .is_some_and(|email| email.eq_ignore_ascii_case(&user.email));
                is_user && !reviewer.state.as_deref().is_some_and(|state| ANSWERED.contains(&state))
            })
        })
        // A repository connected to several projects holds the same merge request once per project.
        .filter(|mr| seen.insert((mr.instance_id, mr.repo_name.clone(), mr.iid)))
        .collect();
    waiting.sort_by_key(|mr| mr.draft);

    let linked = linked_issues(organization_id).await?;
    let issue_ids: Vec<u64> = waiting
        .iter()
        .filter_map(|mr| linked.get(&mr.id))
        .flatten()
        .copied()
        .collect();
    let mut keys: HashMap<u64, String> = HashMap::new();
    if !issue_ids.is_empty() {
        let project_ids: Vec<u64> = projects.iter().map(|project| project.id).collect();
        let issues = Issue::query()
            .filter(Issue::id.is_in(&issue_ids) & Issue::project_id.is_in(&project_ids))
            .get()
            .await?;
        let visible = IssueSecurityService::filter_visible_issues(user, organization_id, issues).await?;
        keys.extend(visible.into_iter().map(|issue| (issue.id, issue.key)));
    }
    Ok(waiting
        .into_iter()
        .map(|merge_request| ReviewRequest {
            issue_keys: linked
                .get(&merge_request.id)
                .into_iter()
                .flatten()
                .filter_map(|id| keys.get(id).cloned())
                .collect(),
            merge_request,
        })
        .collect())
}

/// Whether an administrator has told Compasify which GitLab account belongs to this person.
pub async fn has_linked_account(user: &User, organization_id: u64) -> laravel::Result<bool> {
    let (uid, organization_id) = (user.id as i64, organization_id as i64);
    Ok(db::query!(
        "SELECT 1 AS found FROM gitlab_user_links
         WHERE user_id = {uid} AND organization_id = {organization_id} AND gitlab_username IS NOT NULL LIMIT 1"
    )
    .select_one()
    .await?
    .is_some())
}

/// Open merge requests of a project's repositories that no issue is linked to, in any project of the organization.
pub async fn without_issue(project: &Project) -> laravel::Result<Vec<OpenMergeRequest>> {
    let mut open = open_merge_requests(project.organization_id).await?;
    open.retain(|mr| mr.project_id == project.id);
    if open.is_empty() {
        return Ok(open);
    }
    let linked = linked_issues(project.organization_id).await?;
    open.retain(|mr| !linked.contains_key(&mr.id));
    Ok(open)
}

pub(super) async fn is_linked(mapping: &GitLabRepoMapping, iid: u64) -> laravel::Result<bool> {
    let linked = linked_issues(mapping.organization_id).await?;
    let (mapping_id, iid) = (mapping.id as i64, iid as i64);
    let row =
        db::query!("SELECT id FROM gitlab_merge_requests WHERE gitlab_repo_mapping_id = {mapping_id} AND iid = {iid}")
            .select_one()
            .await?;
    let id = row.map(|row| row.try_get::<i64>("id")).transpose()?;
    Ok(id.is_some_and(|id| linked.contains_key(&(id as u64))))
}

async fn open_merge_requests(organization_id: u64) -> laravel::Result<Vec<OpenMergeRequest>> {
    let organization_id = organization_id as i64;
    db::query!(
        "SELECT mr.id, mr.iid, mr.title, mr.draft, mr.repo_path, mr.source_branch, mr.target_branch, mr.web_url,
                mr.author_username, mr.reviewers, mr.last_activity_at, mapping.project_id, mapping.gitlab_instance_id
         FROM gitlab_merge_requests mr
         JOIN gitlab_repo_mappings mapping ON mapping.id = mr.gitlab_repo_mapping_id
         WHERE mr.organization_id = {organization_id} AND mr.state = 'opened'
         ORDER BY mr.last_activity_at DESC, mr.id DESC"
    )
    .select()
    .await?
    .iter()
    .map(|row| {
        Ok(OpenMergeRequest {
            id: row.try_get::<i64>("id")? as u64,
            project_id: row.try_get::<i64>("project_id")? as u64,
            iid: row.try_get::<i64>("iid")? as u64,
            title: row.try_get("title")?,
            draft: row.try_get("draft")?,
            repo_name: row.try_get("repo_path")?,
            source_branch: row.try_get("source_branch")?,
            target_branch: row.try_get("target_branch")?,
            url: row.try_get("web_url")?,
            author_username: row.try_get("author_username")?,
            last_activity_at: row.try_get("last_activity_at")?,
            reviewers: serde_json::from_value(row.try_get::<Value>("reviewers")?).unwrap_or_default(),
            instance_id: row.try_get::<i64>("gitlab_instance_id")? as u64,
        })
    })
    .collect()
}

/// Issues of each open merge request: named by the merge request or a comment on it, or by its branch or commits.
async fn linked_issues(organization_id: u64) -> laravel::Result<HashMap<u64, Vec<u64>>> {
    let organization_id = organization_id as i64;
    let rows = db::query!(
        "SELECT DISTINCT mr.id AS merge_request_id, link.issue_id
         FROM gitlab_merge_requests mr
         JOIN gitlab_repo_mappings own ON own.id = mr.gitlab_repo_mapping_id
         JOIN gitlab_repo_mappings peer ON peer.gitlab_instance_id = own.gitlab_instance_id
         JOIN issue_dev_links link ON link.dev_integration_id = peer.dev_integration_id AND link.dismissed_at IS NULL
         JOIN issues issue ON issue.id = link.issue_id AND issue.deleted_at IS NULL
         WHERE mr.organization_id = {organization_id} AND mr.state = 'opened'
           AND ((link.kind = 'pull_request' AND link.external_id = 'mr:' || mr.repo_path || '!' || mr.iid)
             OR (link.kind IN ('branch', 'commit') AND link.repo_name = mr.repo_path
                 AND link.branch_name = mr.source_branch))
         ORDER BY mr.id, link.issue_id"
    )
    .select()
    .await?;
    let mut linked: HashMap<u64, Vec<u64>> = HashMap::new();
    for row in &rows {
        linked
            .entry(row.try_get::<i64>("merge_request_id")? as u64)
            .or_default()
            .push(row.try_get::<i64>("issue_id")? as u64);
    }
    Ok(linked)
}
