use laravel::db;
#[cfg(feature = "agent-runtime")]
use laravel::prelude::*;
use serde::Serialize;

#[derive(Clone, Copy, Serialize)]
pub(crate) struct RuntimePreference {
    available: bool,
    enabled: bool,
}

#[derive(db::FromRow)]
struct PreferenceRow {
    enabled: bool,
    #[cfg(feature = "agent-runtime")]
    generation: i64,
}

pub(crate) const fn available() -> bool {
    cfg!(feature = "agent-runtime")
}

pub(crate) async fn project_preference(project_id: u64) -> laravel::Result<RuntimePreference> {
    if !available() {
        return Ok(RuntimePreference {
            available: false,
            enabled: false,
        });
    }
    let id = project_id as i64;
    let row = db::query!("SELECT enabled, generation FROM project_agent_runtime_settings WHERE project_id = {id}")
        .select_one_as::<PreferenceRow>()
        .await?;
    Ok(RuntimePreference {
        available: true,
        enabled: row.is_none_or(|row| row.enabled),
    })
}

pub(crate) async fn user_preference(user_id: u64) -> laravel::Result<RuntimePreference> {
    if !available() {
        return Ok(RuntimePreference {
            available: false,
            enabled: false,
        });
    }
    let id = user_id as i64;
    let row = db::query!("SELECT enabled, generation FROM user_agent_runtime_settings WHERE user_id = {id}")
        .select_one_as::<PreferenceRow>()
        .await?;
    Ok(RuntimePreference {
        available: true,
        enabled: row.is_none_or(|row| row.enabled),
    })
}

pub(crate) async fn set_project(project_id: u64, enabled: bool) -> laravel::Result<()> {
    laravel::abort_unless(available(), 404)?;
    let id = project_id as i64;
    db::query!(
        "INSERT INTO project_agent_runtime_settings (project_id, enabled, generation)
         VALUES ({id}, {enabled}, CASE WHEN {enabled} THEN 0 ELSE 1 END)
         ON CONFLICT (project_id) DO UPDATE SET enabled = EXCLUDED.enabled,
             generation = project_agent_runtime_settings.generation + 1
         WHERE project_agent_runtime_settings.enabled IS DISTINCT FROM EXCLUDED.enabled"
    )
    .insert()
    .await?;
    Ok(())
}

pub(crate) async fn set_user(user_id: u64, enabled: bool) -> laravel::Result<()> {
    laravel::abort_unless(available(), 404)?;
    let id = user_id as i64;
    db::query!(
        "INSERT INTO user_agent_runtime_settings (user_id, enabled, generation)
         VALUES ({id}, {enabled}, CASE WHEN {enabled} THEN 0 ELSE 1 END)
         ON CONFLICT (user_id) DO UPDATE SET enabled = EXCLUDED.enabled,
             generation = user_agent_runtime_settings.generation + 1
         WHERE user_agent_runtime_settings.enabled IS DISTINCT FROM EXCLUDED.enabled"
    )
    .insert()
    .await?;
    Ok(())
}

/// Must be called in the run transaction, after issue and credential locks and
/// before reading claims/runs. These separate rows avoid locking the project's
/// own domain record in the opposite order from ordinary issue writes.
#[cfg(feature = "agent-runtime")]
pub(crate) async fn lock_admission(
    project_id: u64,
    sponsor_id: u64,
) -> laravel::Result<pm_agent_runtime::SettingsFence> {
    use pm_agent_runtime::{Setting, admit};

    let project = project_id as i64;
    let sponsor = sponsor_id as i64;
    db::query!("INSERT INTO project_agent_runtime_settings (project_id) VALUES ({project}) ON CONFLICT DO NOTHING")
        .insert()
        .await?;
    db::query!("INSERT INTO user_agent_runtime_settings (user_id) VALUES ({sponsor}) ON CONFLICT DO NOTHING")
        .insert()
        .await?;
    let project = db::query!(
        "SELECT enabled, generation FROM project_agent_runtime_settings WHERE project_id = {project} FOR SHARE"
    )
    .select_one_as::<PreferenceRow>()
    .await?
    .or_abort(403)?;
    let user =
        db::query!("SELECT enabled, generation FROM user_agent_runtime_settings WHERE user_id = {sponsor} FOR SHARE")
            .select_one_as::<PreferenceRow>()
            .await?
            .or_abort(403)?;
    admit(
        Setting {
            enabled: project.enabled,
            generation: project.generation,
        },
        Setting {
            enabled: user.enabled,
            generation: user.generation,
        },
    )
    .ok_or_else(|| laravel::abort_with(403, "Agent Runtime is disabled by project or sponsor settings."))
}
