use laravel::db;
use laravel::model::row;
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Project, ProjectPolicy, ScheduleBaseline, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Snapshot {
    #[validate(min_value(0), max_value(10))]
    pub slot: i32,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<Snapshot>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        user.authorize(ProjectPolicy::browse, &project).await?;
        user.authorize(ProjectPolicy::administer, &project).await?;
        let issues = super::visible(&user, &project).await?;
        let dates = json!(
            issues
                .iter()
                .map(|i| json!({"id":i.id,"start":i.start_date,"end":i.due_date}))
                .collect::<Vec<_>>()
        );
        ScheduleBaseline::upsert(
            row!([ScheduleBaseline {
                project_id: project.id,
                slot: form.slot,
                dates: dates
            }]),
            (ScheduleBaseline::project_id, ScheduleBaseline::slot),
            [ScheduleBaseline::dates],
        )
        .await?;
        Ok::<(), laravel::Error>(())
    })
    .await?;
    Ok(Redirect::back().into_response())
}
