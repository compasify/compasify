use std::collections::BTreeSet;

use laravel::db;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::models::{Page, PagePolicy};

use super::{Issue, IssuePolicy, TransitionError, User, WorkflowTransition};

const VALID_INPUTS: &[&str] = &["docs", "memories", "parent_issue", "subtasks", "dev_links", "comments"];
const ATTACHMENT_OUTPUTS: &[&str] = &["spec", "test_report", "diff_summary", "checklist"];
const LINK_OUTPUTS: &[&str] = &["pr_link", "doc_link"];

#[derive(Clone, Debug, Serialize)]
pub struct HandoffContract {
    version: u8,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    inputs: Vec<String>,
    outputs: Vec<String>,
}

impl HandoffContract {
    pub fn parse(validators: &Value) -> Result<Option<Self>, &'static str> {
        const INVALID: &str = "Use one handoff validator, version 1, with distinct outputs (spec, test_report, diff_summary, checklist, pr_link, doc_link) and optional distinct inputs.";
        let list = validators.as_array().ok_or("Validators must be an array.")?;
        let field = |v: &Value| v.as_str().is_some_and(|s| !s.trim().is_empty());
        for rule in list {
            match rule["type"].as_str() {
                Some("handoff" | "required_comment" | "require_comment") => (),
                Some("required_field") if field(&rule["field"]) => (),
                Some("required_fields")
                    if rule["fields"]
                        .as_array()
                        .is_some_and(|a| !a.is_empty() && a.iter().all(field)) => {}
                _ => return Err("Unknown or malformed workflow validator."),
            }
        }
        let mut rules = list.iter().filter(|v| v["type"] == "handoff");
        let Some(rule) = rules.next() else { return Ok(None) };
        let Some(obj) = rule.as_object() else {
            return Err(INVALID);
        };
        let outputs = rule["outputs"].as_array().ok_or(INVALID)?;
        let allowed_keys = obj
            .keys()
            .all(|k| matches!(k.as_str(), "type" | "version" | "outputs" | "inputs"));
        if rules.next().is_some() || !allowed_keys || rule["version"] != 1 || !(1..=6).contains(&outputs.len()) {
            return Err(INVALID);
        }

        let mut inputs = Vec::new();
        if let Some(raw_inputs) = obj.get("inputs") {
            let arr = raw_inputs.as_array().ok_or(INVALID)?;
            if arr.is_empty() || arr.len() > VALID_INPUTS.len() {
                return Err(INVALID);
            }
            for item in arr {
                let name = item.as_str().ok_or(INVALID)?.to_owned();
                if !VALID_INPUTS.contains(&name.as_str()) || inputs.contains(&name) {
                    return Err(INVALID);
                }
                inputs.push(name);
            }
        }

        let mut names = Vec::new();
        for kind in outputs {
            let name = kind.as_str().ok_or(INVALID)?.to_owned();
            let valid = ATTACHMENT_OUTPUTS.contains(&name.as_str()) || LINK_OUTPUTS.contains(&name.as_str());
            if !valid || names.contains(&name) {
                return Err(INVALID);
            }
            names.push(name);
        }
        Ok(Some(Self {
            version: 1,
            inputs,
            outputs: names,
        }))
    }

    pub(super) async fn evidence(
        &self,
        actor: &User,
        issue: &Issue,
        transition: &WorkflowTransition,
        submitted: Option<&Value>,
    ) -> Result<Value, TransitionError> {
        let invalid = || TransitionError::Validation {
            message: "Provide valid, distinct evidence on this issue for each handoff output.".into(),
            requires_screen: true,
            requires_comment: false,
            missing_fields: vec!["handoff".into()],
            transition_fields: vec![],
        };
        let files = submitted
            .and_then(Value::as_object)
            .filter(|obj| obj.len() == self.outputs.len())
            .ok_or_else(invalid)?;
        let mut attachment_ids = BTreeSet::new();
        let mut pr_link_id: Option<i64> = None;
        let mut doc_link_id: Option<i64> = None;

        for kind in &self.outputs {
            let id = files
                .get(kind)
                .and_then(Value::as_i64)
                .filter(|id| *id > 0)
                .ok_or_else(invalid)?;
            match kind.as_str() {
                "pr_link" => pr_link_id = Some(id),
                "doc_link" => doc_link_id = Some(id),
                _ => {
                    if !attachment_ids.insert(id) {
                        return Err(invalid());
                    }
                }
            }
        }
        let iid = issue.id as i64;
        if !actor.can(IssuePolicy::view, issue).await? {
            return Err(TransitionError::NotFound);
        }
        // Check in a stable order. FOR SHARE also excludes concurrent soft deletes.
        for id in attachment_ids {
            if db::query!(
                "SELECT id FROM attachments WHERE issue_id = {iid} AND id = {id} AND deleted_at IS NULL FOR SHARE"
            )
            .scalar::<i64>()
            .await?
            .is_none()
            {
                return Err(invalid());
            }
        }
        if let Some(link_id) = pr_link_id {
            if db::query!(
                "SELECT id FROM issue_dev_links WHERE issue_id = {iid} AND id = {link_id} AND kind = 'pull_request' FOR SHARE"
            )
            .scalar::<i64>()
            .await?
            .is_none()
            {
                return Err(invalid());
            }
        }
        if let Some(page_id) = doc_link_id {
            let org_id = issue.organization_id as i64;
            let project_id = issue.project_id as i64;
            let linked = db::query!(
                "SELECT p.id FROM pages p
                 WHERE p.id = {page_id} AND p.organization_id = {org_id} AND p.deleted_at IS NULL
                   AND (
                       EXISTS (SELECT 1 FROM page_logs l WHERE l.page_id = p.id AND l.target_issue_id = {iid})
                       OR EXISTS (SELECT 1 FROM project_pages pp WHERE pp.page_id = p.id AND pp.project_id = {project_id})
                   )
                 FOR SHARE OF p"
            )
            .scalar::<i64>()
            .await?
            .is_some();
            if !linked {
                return Err(invalid());
            }
            let Some(page) = Page::find(page_id as u64).await? else {
                return Err(invalid());
            };
            if !actor.can(PagePolicy::view, &page).await? {
                return Err(invalid());
            }
        }

        let mut payload = json!({
            "transition_id": transition.id,
            "from_status_id": issue.status_id,
            "to_status_id": transition.to_status_id,
            "version": self.version,
            "attachments": files,
        });
        if !self.inputs.is_empty() {
            payload["inputs"] = json!(self.inputs);
        }
        Ok(payload)
    }
}
