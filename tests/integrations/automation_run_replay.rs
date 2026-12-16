use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    AutomationRule, AutomationRuleRun, AutomationRunStatus, Issue, IssueActivity, IssueType, OrgRole,
    OrganizationMember, Project, User,
};
use app::workflows::automation_run::{
    assign_issue_to_candidate, execute_create_subtasks, execute_edit_issue, execute_round_robin,
};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test(app = app::testing::create)]
async fn round_robin_replay_keeps_the_original_assignment_and_cursor(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let candidate = User::factory().create().await?;
    let org = create_organization_with_defaults(&actor, "Round Robin Replay", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: candidate.id,
        role: OrgRole::Admin,
        joined_at: laravel::now(),
    })
    .await?;
    app.post("/projects")
        .acting_as(&actor)
        .json(json!({"key":"ROTATE", "name":"Round Robin Replay", "template":"scrum", "access_level":"open"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("ROTATE"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let mut issues = Vec::new();
    for summary in ["First assignment", "Next assignment"] {
        app.post(format!("/projects/{}/issues", project.id))
            .acting_as(&actor)
            .json(json!({"issue_type_id":task.id, "summary":summary}))
            .await
            .assert_status(201);
        issues.push(
            Issue::first_where(Issue::project_id.eq(project.id) & Issue::summary.eq(summary))
                .await?
                .unwrap(),
        );
    }
    let rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Rotation",
        actor_user_id: actor.id,
        trigger_type: "issue_created",
        is_enabled: true,
    })
    .await?;
    let run = create!(AutomationRuleRun {
        automation_rule_id: rule.id,
        trigger_issue_id: Some(issues[0].id),
        status: AutomationRunStatus::Running,
        started_at: laravel::now(),
    })
    .await?;
    let action = json!({"mode":"round_robin", "candidate_user_ids":[actor.id, candidate.id]});
    let detail = execute_round_robin(run.id, "first", rule.id, issues[0].clone(), &actor, &action, 1).await?;
    let replay = execute_round_robin(run.id, "first", rule.id, issues[0].clone(), &actor, &action, 1).await?;
    assert_eq!(detail, replay);
    assert_eq!(Issue::find_or_fail(issues[0].id).await?.assignee_id, Some(actor.id));
    assert_eq!(
        AutomationRule::find_or_fail(rule.id).await?.trigger_config["round_robin_cursor"],
        1
    );

    let mut suspended = actor.clone();
    update!(suspended {
        suspended_at: Some(laravel::now())
    })
    .await?;
    assert!(
        execute_round_robin(run.id, "second", rule.id, issues[1].clone(), &actor, &action, 1)
            .await
            .is_err()
    );
    assert_eq!(
        AutomationRule::find_or_fail(rule.id).await?.trigger_config["round_robin_cursor"],
        1
    );
    assert_eq!(
        AutomationRuleRun::find_or_fail(run.id)
            .await?
            .steps_log
            .as_array()
            .unwrap()
            .len(),
        1
    );

    update!(suspended { suspended_at: None }).await?;
    let mut inactive_candidate = candidate.clone();
    update!(inactive_candidate {
        suspended_at: Some(laravel::now())
    })
    .await?;
    let stale_selection = assign_issue_to_candidate(rule.id, issues[1].clone(), &actor, Some(candidate.id), 1)
        .await
        .unwrap_err();
    assert_eq!(stale_selection.status().as_u16(), 422);
    assert_ne!(Issue::find_or_fail(issues[1].id).await?.assignee_id, Some(candidate.id));
    assert_eq!(
        AutomationRule::find_or_fail(rule.id).await?.trigger_config["round_robin_cursor"],
        1
    );
    update!(inactive_candidate { suspended_at: None }).await?;
    let activity_count = IssueActivity::query()
        .filter(IssueActivity::issue_id.eq(issues[1].id))
        .count()
        .await?;
    let mut archived = issues[1].clone();
    update!(archived {
        archived_at: Some(laravel::now())
    })
    .await?;
    let edit_error = execute_edit_issue(
        rule.id,
        issues[1].clone(),
        &actor,
        &json!({"summary":"Must not edit archived issue"}),
        1,
    )
    .await
    .unwrap_err();
    assert_eq!(edit_error.status().as_u16(), 404);
    let assign_error = execute_round_robin(run.id, "second", rule.id, issues[1].clone(), &actor, &action, 1)
        .await
        .unwrap_err();
    assert_eq!(assign_error.status().as_u16(), 404);
    let unchanged = Issue::find_or_fail(issues[1].id).await?;
    assert_eq!(unchanged.summary, issues[1].summary);
    assert_eq!(unchanged.assignee_id, issues[1].assignee_id);
    assert_eq!(
        IssueActivity::query()
            .filter(IssueActivity::issue_id.eq(issues[1].id))
            .count()
            .await?,
        activity_count
    );
    assert_eq!(
        AutomationRule::find_or_fail(rule.id).await?.trigger_config["round_robin_cursor"],
        1
    );
    update!(archived { archived_at: None }).await?;
    execute_round_robin(run.id, "second", rule.id, issues[1].clone(), &actor, &action, 1).await?;
    assert_eq!(Issue::find_or_fail(issues[1].id).await?.assignee_id, Some(candidate.id));
    assert_eq!(
        AutomationRule::find_or_fail(rule.id).await?.trigger_config["round_robin_cursor"],
        0
    );
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn replaying_committed_subtask_step_does_not_duplicate_children(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let org = create_organization_with_defaults(&actor, "Subtask Replay", None).await?;
    app.post("/projects")
        .acting_as(&actor)
        .json(json!({"key":"REPLAY", "name":"Subtask Replay", "template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("REPLAY"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    app.post(format!("/projects/{}/issues", project.id))
        .acting_as(&actor)
        .json(json!({"issue_type_id": task.id, "summary": "Replay parent"}))
        .await
        .assert_status(201);
    let parent = Issue::first_where(Issue::project_id.eq(project.id) & Issue::summary.eq("Replay parent"))
        .await?
        .unwrap();
    let rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Replay draft",
        actor_user_id: actor.id,
        trigger_type: "issue_created",
        is_enabled: true,
    })
    .await?;
    let run = create!(AutomationRuleRun {
        automation_rule_id: rule.id,
        trigger_issue_id: Some(parent.id),
        status: AutomationRunStatus::Running,
        started_at: laravel::now(),
    })
    .await?;
    let action = json!({"type":"create_subtasks", "subtasks":[{"summary":"First child"}, {"summary":"Second child"}]});
    let first = execute_create_subtasks(
        run.id,
        "workflow:action_0_create_subtasks",
        parent.clone(),
        &actor,
        &action,
        1,
    )
    .await?;
    let replay = execute_create_subtasks(
        run.id,
        "workflow:action_0_create_subtasks",
        parent.clone(),
        &actor,
        &action,
        1,
    )
    .await?;
    assert_eq!(replay, first);
    assert_eq!(
        Issue::query().filter(Issue::parent_id.eq(parent.id)).get().await?.len(),
        2
    );
    let run = AutomationRuleRun::find_or_fail(run.id).await?;
    assert_eq!(run.steps_log.as_array().unwrap().len(), 1);
    assert_eq!(run.steps_log[0]["created_issue_ids"].as_array().unwrap().len(), 2);

    let mut archived = parent.clone();
    update!(archived {
        archived_at: Some(laravel::now())
    })
    .await?;
    let denied = execute_create_subtasks(run.id, "workflow:archived_parent", parent.clone(), &actor, &action, 1)
        .await
        .unwrap_err();
    assert_eq!(denied.status().as_u16(), 404);
    assert_eq!(Issue::query().filter(Issue::parent_id.eq(parent.id)).count().await?, 2);
    assert_eq!(AutomationRuleRun::find_or_fail(run.id).await?.steps_log, run.steps_log);
    update!(archived { archived_at: None }).await?;

    let mut suspended = actor.clone();
    update!(suspended {
        suspended_at: Some(laravel::now())
    })
    .await?;
    assert!(
        execute_create_subtasks(
            run.id,
            "workflow:action_1_create_subtasks",
            parent.clone(),
            &actor,
            &action,
            1
        )
        .await
        .is_err()
    );
    assert_eq!(
        Issue::query().filter(Issue::parent_id.eq(parent.id)).get().await?.len(),
        2
    );
    assert_eq!(AutomationRuleRun::find_or_fail(run.id).await?.steps_log, run.steps_log);
    Ok(())
}
