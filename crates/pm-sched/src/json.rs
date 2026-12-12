use crate::{Project, Scheduled, TaskUid};
use plannercraft_core::{AssignmentSchedule, EffectiveCalendar};
use serde::{Serialize, Serializer, ser::SerializeStruct};
use std::collections::BTreeMap;

fn parse(document: &str) -> Result<Project, String> {
    serde_json::from_str(document).map_err(|e| format!("Invalid project: {e}"))
}

fn encode(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string(value).map_err(|e| e.to_string())
}

pub fn schedule_json(project: &str) -> Result<String, String> {
    encode(&crate::schedule(&parse(project)?)?)
}

pub fn explain_date_json(project: &str, task: u32) -> Result<String, String> {
    encode(&crate::explain_date(&parse(project)?, TaskUid::new(task))?)
}

pub fn explain_finish_json(project: &str, task: u32) -> Result<String, String> {
    encode(&crate::explain_finish(&parse(project)?, TaskUid::new(task))?)
}

pub fn what_if_json(project: &str, candidate: &str) -> Result<String, String> {
    encode(&crate::what_if(&parse(project)?, &parse(candidate)?)?)
}

pub fn level_resources_json(project: &str) -> Result<String, String> {
    encode(&crate::level_resources(&parse(project)?)?)
}

pub fn capture_baseline_json(project: &str, number: u32, overwrite: bool) -> Result<String, String> {
    encode(&crate::capture_baseline(&parse(project)?, number, overwrite)?)
}

pub fn capture_baseline_audited_json(project: &str, number: u32, overwrite: bool) -> Result<String, String> {
    encode(&crate::capture_baseline_audited(&parse(project)?, number, overwrite)?)
}

impl Serialize for Scheduled {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("Schedule", 8)?;
        state.serialize_field("project_start", &self.project_start)?;
        state.serialize_field("project_finish", &self.project_finish)?;
        state.serialize_field("project_summary", &self.project_summary)?;
        state.serialize_field("tasks", &self.tasks)?;
        state.serialize_field("order", &self.order)?;
        state.serialize_field("diagnostics", &self.diagnostics)?;
        let assignments: BTreeMap<_, _> = self
            .assignments
            .iter()
            .map(|(id, assignment)| (id, AssignmentView(assignment)))
            .collect();
        state.serialize_field("assignments", &assignments)?;
        state.serialize_field("resources", &self.resources)?;
        state.end()
    }
}

// The pinned core internally tags EffectiveCalendar, but JSON cannot internally tag
// a scalar UID. Give those variants a named `uid` alongside the `kind` tag.
struct AssignmentView<'a>(&'a AssignmentSchedule);

impl Serialize for AssignmentView<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let a = self.0;
        let mut state = serializer.serialize_struct("AssignmentSchedule", 11)?;
        state.serialize_field("task", &a.task)?;
        state.serialize_field("resource", &a.resource)?;
        state.serialize_field("role", &a.role)?;
        state.serialize_field("span", &a.span)?;
        state.serialize_field("late", &a.late)?;
        state.serialize_field("duration", &a.duration)?;
        state.serialize_field("work", &a.work)?;
        state.serialize_field("effective_units", &a.effective_units)?;
        let calendar = match a.calendar {
            EffectiveCalendar::Project(uid) => serde_json::json!({"kind":"project", "uid":uid}),
            EffectiveCalendar::Task(uid) => serde_json::json!({"kind":"task", "uid":uid}),
            EffectiveCalendar::Resource(uid) => serde_json::json!({"kind":"resource", "uid":uid}),
            EffectiveCalendar::Intersection { task, resource } => {
                serde_json::json!({"kind":"intersection", "task":task, "resource":resource})
            }
            EffectiveCalendar::Elapsed => serde_json::json!({"kind":"elapsed"}),
        };
        state.serialize_field("calendar", &calendar)?;
        state.serialize_field("actual", &a.actual)?;
        state.serialize_field("remaining_start", &a.remaining_start)?;
        state.end()
    }
}
