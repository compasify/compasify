use std::collections::BTreeSet;

use laravel::db;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use super::{Issue, IssuePolicy, TransitionError, User, WorkflowTransition};

#[derive(Clone, Debug, Serialize)]
pub struct HandoffContract {
    version: u8,
    outputs: Vec<String>,
}

impl HandoffContract {
    pub fn parse(validators: &Value) -> Result<Option<Self>, &'static str> {
        const INVALID: &str = "Use one handoff validator, version 1, with distinct outputs: spec, test_report, diff_summary or checklist.";
        let list = validators.as_array().ok_or("Validators must be an array.")?;
        let field = |v: &Value| v.as_str().is_some_and(|s| !s.trim().is_empty());
        for rule in list {
            match rule["type"].as_str() {
                Some("handoff" | "required_comment" | "require_comment") => (),
                Some("required_field") if field(&rule["field"]) => (),
                Some("required_fields")
                    if rule["fields"]
                        .as_array()
                        .is_some_and(|a| !a.is_empty() && a.iter().all(field)) =>
                {
                    ()
                }
                _ => return Err("Unknown or malformed workflow validator."),
            }
        }
        let mut rules = list.iter().filter(|v| v["type"] == "handoff");
        let Some(rule) = rules.next() else { return Ok(None) };
        let outputs = rule["outputs"].as_array().ok_or(INVALID)?;
        if rules.next().is_some()
            || rule.as_object().map(|obj| obj.len()) != Some(3)
            || rule["version"] != 1
            || !(1..=4).contains(&outputs.len())
        {
            return Err(INVALID);
        }
        let mut names = Vec::new();
        for kind in outputs {
            let name = kind.as_str().ok_or(INVALID)?.to_owned();
            if !matches!(name.as_str(), "spec" | "test_report" | "diff_summary" | "checklist") || names.contains(&name)
            {
                return Err(INVALID);
            }
            names.push(name);
        }
        Ok(Some(Self {
            version: 1,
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
            message: "Provide a distinct, available attachment on this issue for each handoff output.".into(),
            requires_screen: true,
            requires_comment: false,
            missing_fields: vec!["handoff".into()],
            transition_fields: vec![],
        };
        let files = submitted
            .and_then(Value::as_object)
            .filter(|obj| obj.len() == self.outputs.len())
            .ok_or_else(invalid)?;
        let mut ids = BTreeSet::new();
        for kind in &self.outputs {
            let id = files
                .get(kind)
                .and_then(Value::as_i64)
                .filter(|id| *id > 0)
                .ok_or_else(invalid)?;
            if !ids.insert(id) {
                return Err(invalid());
            }
        }
        let iid = issue.id as i64;
        if !actor.can(IssuePolicy::view, issue).await? {
            return Err(TransitionError::NotFound);
        }
        // Check in a stable order. FOR SHARE also excludes concurrent soft deletes.
        for id in ids {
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
        Ok(
            json!({"transition_id":transition.id,"from_status_id":issue.status_id,"to_status_id":transition.to_status_id,
            "version":self.version,"attachments":files}),
        )
    }
}
