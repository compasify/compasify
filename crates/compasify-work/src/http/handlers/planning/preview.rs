use compasify_sched::core::{
    Assignment, AssignmentUid, Link, Moment, ProjectInit, Resource, ResourceUid, ScheduleAnchor, Task, TaskUid,
};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::models::{Project, ProjectPolicy, User};

static PREVIEW_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

// Seed both calculation paths with the pinned core's actual defaults and calendar definitions.
pub(super) fn template() -> laravel::Result<Value> {
    let today: Moment = format!("{}T08:00", laravel::now().date())
        .parse()
        .map_err(|_| laravel::abort(500))?;
    let project = compasify_sched::Project::new(ProjectInit {
        name: "Compasify".into(),
        anchor: ScheduleAnchor::FromStart(today),
        current_date: today,
        calendar_names: Default::default(),
    });
    let task = Task::new(TaskUid::new(1), String::new(), &project.options);
    let resource = Resource::new(ResourceUid::new(1), String::new());
    let assignment = Assignment::new(AssignmentUid::new(1), task.uid(), Some(resource.uid()));
    Ok(
        json!({"project":project,"task":task,"link":Link::finish_to_start(task.uid()),"resource":resource,"assignment":assignment}),
    )
}

#[laravel::input]
#[validate(authenticated)]
pub struct Preview {
    #[validate(max_length(32))]
    pub operation: String,
    #[validate(max_length(4000000))]
    pub document: String,
    #[validate(max_length(4000000))]
    pub candidate: Option<String>,
    pub task: Option<u32>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<Preview>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let (form, request) = input.into_parts();
    if request.content().is_some_and(|body| body.len() > 5_000_000)
        || form.document.len() + form.candidate.as_ref().map_or(0, String::len) > 4_000_000
    {
        return Err(laravel::abort(413));
    }
    let slot = PREVIEW_SLOTS.try_acquire().map_err(|_| laravel::abort(429))?;
    let result = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        calculate(form)
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    match result {
        Ok(output) => Ok(Json(output).into_response()),
        Err(message) => invalid!(document => message),
    }
}

// Stateless: IDs refer only to rows of the supplied document, never to database records.
fn calculate(input: Preview) -> Result<Value, String> {
    let parse = |raw: &str| -> Result<compasify_sched::Project, String> {
        let project: compasify_sched::Project = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        if project.tasks.len() > 2000
            || project.tasks.iter().map(|task| task.predecessors.len()).sum::<usize>() > 8000
            || project.assignments.len() > 2000
            || project.calendars.len() > 64
            || project.resources.len() > 2000
        {
            return Err("Schedule exceeds preview limits.".into());
        }
        Ok(project)
    };
    let project = parse(&input.document)?;
    match input.operation.as_str() {
        "schedule" => Ok(json!(compasify_sched::schedule(&project)?)),
        "what_if" => Ok(json!(compasify_sched::what_if(
            &project,
            &parse(input.candidate.as_deref().ok_or("Missing scenario")?)?
        )?)),
        "level_resources" if project.tasks.len() <= 500 => Ok(json!(compasify_sched::level_resources(&project)?)),
        "explain_date" => Ok(json!(compasify_sched::explain_date(
            &project,
            TaskUid::new(input.task.ok_or("Missing task")?)
        )?)),
        "explain_finish" => Ok(json!(compasify_sched::explain_finish(
            &project,
            TaskUid::new(input.task.ok_or("Missing task")?)
        )?)),
        _ => Err("Unsupported preview or leveling limit exceeded.".into()),
    }
}
