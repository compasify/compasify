//! Read only on an authorized issue. Never project the technical import user's
//! profile as the identity of an unmatched historical contributor.
use crate::models::{Issue, User, UserSummary};
use laravel::db;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(db::FromRow)]
struct Origin {
    kind: String,
    target: i64,
    display_name: String,
    position: Option<i32>,
    user_id: Option<i64>,
}

pub struct Authors(HashMap<(String, i64), Origin>);

impl Authors {
    pub async fn for_issue(issue: &Issue) -> laravel::Result<Self> {
        let id = issue.id as i64;
        let org = issue.organization_id as i64;
        let rows = db::query!(
            "SELECT x.kind,x.target,a.display_name,a.user_id,c.position
             FROM sync_graph_content c JOIN sync_historical_authors a
             ON a.connection_id=c.connection_id AND a.organization_id={org} AND a.id=c.author_id
             CROSS JOIN LATERAL (
                SELECT 'comment' AS kind,c.comment_id AS target UNION ALL
                SELECT 'worklog',c.worklog_id UNION ALL SELECT 'attachment',c.attachment_id UNION ALL
                SELECT 'detail',d.id FROM issue_activities d WHERE d.sync_content_id=c.id AND d.issue_id={id}
             ) x WHERE c.issue_id={id} AND c.private_cipher IS NULL AND x.target IS NOT NULL"
        )
        .select_as::<Origin>()
        .await?;
        Ok(Self(
            rows.into_iter().map(|r| ((r.kind.clone(), r.target), r)).collect(),
        ))
    }

    pub fn has_journals(&self) -> bool {
        self.0.values().any(|r| r.position.is_some())
    }

    pub fn source_order(&self, kind: &str, id: u64) -> (i32, u64) {
        let position = self
            .0
            .get(&(kind.to_owned(), id as i64))
            .and_then(|r| r.position)
            .unwrap_or(i32::MAX);
        (position, id)
    }

    pub fn display(&self, kind: &str, id: u64, local: &User) -> UserSummary {
        let Some(origin) = self.0.get(&(kind.to_owned(), id as i64)) else {
            return local.to_summary();
        };
        if origin.user_id == Some(local.id as i64) {
            return UserSummary {
                name: origin.display_name.clone(),
                ..local.to_summary()
            };
        }
        UserSummary {
            id: 0,
            name: origin.display_name.clone(),
            email: String::new(),
            avatar_url: None,
            job_title: None,
            department: None,
            timezone: "UTC".to_owned(),
            locale: "en".to_owned(),
            theme: String::new(),
            ui_density: String::new(),
            email_verified_at: None,
            active_organization_id: None,
            has_password: false,
            provider: None,
            auth_source: "historical".to_owned(),
            is_super_admin: false,
            is_suspended: false,
            two_factor_enabled: false,
            two_factor_confirmed_at: None,
            ooo_until: None,
            ooo_message: None,
        }
    }

    pub fn api(&self, kind: &str, mut value: Value) -> Value {
        let Some(id) = value["id"].as_i64() else { return value };
        if let Some(origin) = self.0.get(&(kind.to_owned(), id)) {
            let key = if kind == "attachment" { "uploader" } else { "author" };
            value[format!("{key}_id")] = json!(origin.user_id);
            value[key] = json!({"id":origin.user_id,"name":origin.display_name,"historical":true});
        }
        value
    }
}
