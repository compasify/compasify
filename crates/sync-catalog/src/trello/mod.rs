//! Trello REST 1: compare the board card census with the cards under each
//! list. No requests go to arbitrary list IDs or to URLs in the response.
use std::collections::BTreeMap;

use integration_sync::{Page, Timestamp};
use serde::Deserialize;

use crate::container::{Graph, credential};
use crate::{Adapter, Failure, Reader, Result, Site};

pub const KINDS: &[&str] = &["source_project", "list", "issue"];
const CARD_FIELDS: &str = "idBoard,idList,name,closed,dateLastActivity";
const MAX_RESULTS: usize = 1000;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub workspace_id: String,
    pub member_id: String,
    pub board_id: String,
    pub key: String,
    pub token: String,
}

pub struct Client(Settings);

fn valid(id: &str) -> bool {
    id.len() == 24
        && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && id.bytes().any(|b| b != b'0')
}

impl Client {
    pub fn new(s: Settings) -> Result<Self> {
        if ![&s.member_id, &s.workspace_id, &s.board_id].iter().all(|id| valid(id))
            || !credential(&s.token)
            || !credential(&s.key)
            || s.key.len() > 256
            || s.key == s.token
            || [&s.member_id, &s.workspace_id, &s.board_id]
                .iter()
                .any(|id| id.contains(&s.key) || id.contains(&s.token))
        {
            return Err(Failure::Configuration);
        }
        Ok(Self(s))
    }

    pub fn instance(&self) -> String {
        format!("trello:{}", self.0.workspace_id)
    }

    pub fn scope(&self) -> String {
        format!("v1;member={};board={}", self.0.member_id, self.0.board_id)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Viewer {
    id: String,
    confirmed: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Board {
    id: String,
    id_organization: String,
    name: String,
    closed: bool,
    prefs: Preferences,
}

// prefs also contains board appearance options; only the audience is used.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Preferences {
    permission_level: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Membership {
    id: String,
    id_member: String,
    member_type: String,
    unconfirmed: bool,
    deactivated: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct List {
    id: String,
    id_board: String,
    name: String,
    closed: bool,
    cards: Vec<Card>,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Card {
    id: String,
    id_board: String,
    id_list: String,
    name: String,
    closed: bool,
    date_last_activity: Timestamp,
}

#[async_trait::async_trait]
impl Adapter for Client {
    fn site(&self) -> Result<Site> {
        let auth = format!(
            r#"OAuth oauth_consumer_key="{}", oauth_token="{}""#,
            self.0.key, self.0.token
        );
        Site::new("https://api.trello.com")?.header("authorization", &auth)
    }

    async fn acquire(&self, reader: &mut Reader<'_>) -> Result<Page> {
        let s = &self.0;
        let viewer: Viewer = reader.get("/1/members/me", &[("fields", "confirmed")]).await?;
        if viewer.id != s.member_id || !viewer.confirmed {
            return Err(Failure::Permission);
        }
        let path = format!("/1/boards/{}", s.board_id);
        let board: Board = reader
            .get(&path, &[("fields", "name,idOrganization,closed,prefs")])
            .await?;
        if board.id != s.board_id
            || board.id_organization != s.workspace_id
            || board.closed
            || board.prefs.permission_level != "org"
        {
            return Err(Failure::Permission);
        }
        let members: Vec<Membership> = reader.get(&format!("{path}/memberships"), &[("filter", "all")]).await?;
        if members.len() >= MAX_RESULTS {
            return Err(Failure::Limit);
        }
        let mut matching = members.into_iter().filter(|m| m.id_member == viewer.id);
        let member = matching.next().ok_or(Failure::Permission)?;
        if matching.next().is_some()
            || !valid(&member.id)
            || member.deactivated
            || member.unconfirmed
            || !matches!(member.member_type.as_str(), "normal" | "admin" | "observer")
        {
            return Err(Failure::Permission);
        }

        let lists: Vec<List> = reader
            .get(
                &format!("{path}/lists"),
                &[
                    ("filter", "all"),
                    ("fields", "idBoard,name,closed"),
                    ("cards", "all"),
                    ("card_fields", CARD_FIELDS),
                ],
            )
            .await?;
        if lists.len() >= MAX_RESULTS {
            return Err(Failure::Limit);
        }
        let mut graph = Graph::default();
        graph.named("source_project", &board.id, board.name, None)?;
        let mut nested = BTreeMap::new();
        for list in lists {
            if list.closed || list.id_board != board.id || !valid(&list.id) {
                return Err(Failure::Permission);
            }
            let key = graph.named("list", &list.id, list.name, None)?;
            graph.link(&key, "project", "source_project", &board.id)?;
            for card in list.cards {
                if card.closed || !valid(&card.id) || card.id_board != board.id || card.id_list != list.id {
                    return Err(Failure::Permission);
                }
                if nested.insert(card.id.clone(), card).is_some() {
                    return Err(Failure::Inconsistent);
                }
                // A full page is ambiguous. Trello "before" derives a creation
                // time from a Mongo ID; do not skip a same-second boundary.
                if nested.len() >= MAX_RESULTS {
                    return Err(Failure::Limit);
                }
            }
        }
        let cards: Vec<Card> = reader
            .get(
                &format!("{path}/cards"),
                &[("filter", "all"), ("fields", CARD_FIELDS), ("limit", "1000")],
            )
            .await?;
        if cards.len() >= MAX_RESULTS {
            return Err(Failure::Limit);
        }
        for card in cards {
            if nested.remove(&card.id).as_ref() != Some(&card) {
                return Err(Failure::Inconsistent);
            }
            let key = graph.issue(&card.id, card.name, card.date_last_activity, &card.id_list)?;
            graph.link(&key, "list", "list", &card.id_list)?;
        }
        if !nested.is_empty() {
            return Err(Failure::Inconsistent);
        }
        graph.finish(&[&s.key, &s.token])
    }
}

#[cfg(test)]
mod tests;
