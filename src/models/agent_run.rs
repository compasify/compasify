use laravel::db;

#[derive(db::FromRow)]
pub(crate) struct AgentRun {
    pub id: i64,
    pub organization_id: i64,
    pub project_id: i64,
    pub agent_account_id: i64,
    pub credential_id: i64,
    pub project_runtime_generation: i64,
    pub sponsor_runtime_generation: i64,
    pub issue_id: i64,
    pub assignment_activity_id: i64,
    pub delivery_id: Option<i64>,
    pub delivery_attempt: Option<i32>,
    pub lease_id: i64,
    pub root_run_id: Option<i64>,
    pub parent_run_id: Option<i64>,
    pub hop: i32,
    pub trigger_kind: String,
    pub state: String,
    pub version: i64,
    pub started_at: i64,
    pub ended_at: Option<i64>,
}
