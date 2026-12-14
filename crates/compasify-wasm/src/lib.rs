//! Synchronous, stateless bindings. Pass JSON.stringify(project); parse the returned JSON.
//! Invalid documents and failed calculations throw the same error as the native API.

#![forbid(unsafe_code)]

use compasify_sched::{Project, TaskUid};
use wasm_bindgen::prelude::*;

// Cap the synchronous browser path before CPM, including both sides of a scenario.
fn parse(document: &str, max_tasks: usize) -> Result<Project, String> {
    if document.len() > 4_000_000 {
        return Err("Schedule exceeds browser document limit".into());
    }
    let project: Project = serde_json::from_str(document).map_err(|e| format!("Invalid project: {e}"))?;
    if project.tasks.len() > max_tasks
        || project.assignments.len() > 2000
        || project.resources.len() > 2000
        || project.calendars.len() > 64
        || project.tasks.iter().map(|t| t.predecessors.len()).sum::<usize>() > 10_000
        || project.calendars.iter().map(|c| c.exceptions().len()).sum::<usize>() > 1000
    {
        return Err("Schedule exceeds browser calculation limits".into());
    }
    Ok(project)
}

#[wasm_bindgen]
pub fn schedule(project: &str) -> Result<String, String> {
    serde_json::to_string(&compasify_sched::schedule(&parse(project, 2000)?)?).map_err(|e| e.to_string())
}

#[wasm_bindgen]
pub fn explain_date(project: &str, task_uid: u32) -> Result<String, String> {
    serde_json::to_string(&compasify_sched::explain_date(
        &parse(project, 2000)?,
        TaskUid::new(task_uid),
    )?)
    .map_err(|e| e.to_string())
}

#[wasm_bindgen]
pub fn explain_finish(project: &str, task_uid: u32) -> Result<String, String> {
    serde_json::to_string(&compasify_sched::explain_finish(
        &parse(project, 2000)?,
        TaskUid::new(task_uid),
    )?)
    .map_err(|e| e.to_string())
}

#[wasm_bindgen]
pub fn what_if(project: &str, candidate: &str) -> Result<String, String> {
    serde_json::to_string(&compasify_sched::what_if(
        &parse(project, 2000)?,
        &parse(candidate, 2000)?,
    )?)
    .map_err(|e| e.to_string())
}

#[wasm_bindgen]
pub fn level_resources(project: &str) -> Result<String, String> {
    serde_json::to_string(&compasify_sched::level_resources(&parse(project, 500)?)?).map_err(|e| e.to_string())
}

#[wasm_bindgen]
pub fn capture_baseline(project: &str, number: u32, overwrite: bool) -> Result<String, String> {
    serde_json::to_string(&compasify_sched::capture_baseline(
        &parse(project, 2000)?,
        number,
        overwrite,
    )?)
    .map_err(|e| e.to_string())
}

#[wasm_bindgen]
pub fn capture_baseline_audited(project: &str, number: u32, overwrite: bool) -> Result<String, String> {
    serde_json::to_string(&compasify_sched::capture_baseline_audited(
        &parse(project, 2000)?,
        number,
        overwrite,
    )?)
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use compasify_sched::core::{Project, ProjectInit, ScheduleAnchor, Task, TaskUid};
    use serde_json::Value;

    #[test]
    fn synchronous_bindings_cap_both_scenario_documents_and_leveling() {
        let start = "2026-10-19T08:00".parse().unwrap();
        let mut project = Project::new(ProjectInit {
            name: "Large".into(),
            anchor: ScheduleAnchor::FromStart(start),
            current_date: start,
            calendar_names: Default::default(),
        });
        let original = serde_json::to_string(&project).unwrap();
        for id in 1..=501 {
            project
                .tasks
                .push(Task::new(TaskUid::new(id), id.to_string(), &project.options))
                .unwrap();
        }
        let oversized = serde_json::to_string(&project).unwrap();
        assert!(super::level_resources(&oversized).unwrap_err().contains("limits"));
        let too_long = " ".repeat(4_000_001);
        assert!(super::what_if(&original, &too_long).unwrap_err().contains("limit"));
        assert!(super::what_if(&too_long, &original).unwrap_err().contains("limit"));
    }

    #[test]
    fn binding_contract_round_trips_a_constrained_scenario() {
        let start = "2026-10-19T08:00".parse().unwrap();
        let mut project = Project::new(ProjectInit {
            name: "Browser".into(),
            anchor: ScheduleAnchor::FromStart(start),
            current_date: start,
            calendar_names: Default::default(),
        });
        project
            .tasks
            .push(Task::new(TaskUid::new(7), "Item".into(), &project.options))
            .unwrap();
        let original = serde_json::to_string(&project).unwrap();
        let mut candidate: Value = serde_json::from_str(&original).unwrap();
        candidate["tasks"][0]["constraint"] = serde_json::json!({"type":"must_start_on","date":"2026-10-21T08:00"});
        let candidate = candidate.to_string();
        let preview: Value = serde_json::from_str(&super::what_if(&original, &candidate).unwrap()).unwrap();
        assert_eq!(preview["changes"][0]["before"]["start"], "2026-10-19T08:00");
        assert_eq!(preview["changes"][0]["after"]["start"], "2026-10-21T08:00");
        let finish: Value = serde_json::from_str(&super::explain_finish(&candidate, 7).unwrap()).unwrap();
        assert_eq!(finish["date"], "2026-10-21T17:00");
        assert!(super::schedule("{}").is_err());
        assert!(super::explain_date(&original, 99).is_err());
    }
}
