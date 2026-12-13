use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Group, GroupMember, Issue, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, IssueType, OrgRole,
    OrganizationMember, PortfolioPlan, Project, SecurityMemberType, Sprint, Team, User,
};
use laravel::model::{create, update};
use laravel::testing::prelude::*;

async fn project(app: &Application, owner: &User, org_id: u64, key: &str) -> laravel::Result<Project> {
    app.post("/projects")
        .acting_as(owner)
        .json(json!({"key":key,"name":key,"template":"scrum","access_level":"open"}))
        .await
        .assert_redirect();
    Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq(key))
        .await?
        .or_abort(404)
}

async fn issue(app: &Application, owner: &User, project: &Project, summary: &str) -> laravel::Result<Issue> {
    let task =
        IssueType::first_where(IssueType::organization_id.eq(project.organization_id) & IssueType::slug.eq("task"))
            .await?
            .or_abort(404)?;
    let body = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(owner)
        .json(json!({"issue_type_id":task.id,"summary":summary,"start_date":"2026-03-09","due_date":"2026-03-09"}))
        .await
        .assert_created()
        .json();
    Issue::find_or_fail(body["id"].as_u64().unwrap()).await
}

#[laravel::test]
async fn capacity_and_portfolio_run_from_authorized_project_work(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Planning workspace", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: viewer.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    let users = Group::first_where(Group::organization_id.eq(org.id) & Group::slug.eq("users"))
        .await?
        .unwrap();
    create!(GroupMember {
        group_id: users.id,
        user_id: viewer.id,
    })
    .await?;

    let mut first = project(&app, &owner, org.id, "PLAN").await?;
    let second = project(&app, &owner, org.id, "SHIP").await?;
    let mut prepare = issue(&app, &owner, &first, "Prepare release").await?;
    let release = issue(&app, &owner, &second, "Ship release").await?;
    let mut secret = issue(&app, &owner, &first, "Private verification").await?;
    let independent = issue(&app, &owner, &second, "Independent task").await?;
    for (from, to) in [
        (prepare.id, release.id),
        (release.id, secret.id),
        (prepare.id, secret.id),
    ] {
        app.post(format!("/issues/{from}/links"))
            .acting_as(&owner)
            .json(json!({"target_issue_id":to,"link_type":"blocks"}))
            .await
            .assert_created();
    }

    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Restricted verification",
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Owner only",
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;
    update!(first {
        issue_security_scheme_id: Some(scheme.id),
    })
    .await?;
    update!(secret {
        security_level_id: Some(level.id),
    })
    .await?;

    let base = format!("/projects/{}", first.id);
    let team = create!(Team {
        organization_id: org.id,
        name: "Release Engineering",
        handle: "release-engineering",
    })
    .await?;
    app.post(format!("{base}/teams"))
        .acting_as(&owner)
        .json(json!({"team_id":team.id}))
        .await
        .assert_created();
    let sprint = create!(Sprint {
        project_id: first.id,
        name: "Release sprint",
        start_date: Some("2026-03-09T00:00:00Z".parse::<laravel::time::Timestamp>().unwrap()),
        end_date: Some("2026-03-13T00:00:00Z".parse::<laravel::time::Timestamp>().unwrap()),
    })
    .await?;
    update!(prepare {
        team_id: Some(team.id),
        sprint_id: Some(sprint.id),
        remaining_estimate_minutes: Some(360),
        story_points: Some(5.0),
    })
    .await?;
    update!(secret {
        team_id: Some(team.id),
        sprint_id: Some(sprint.id),
        remaining_estimate_minutes: Some(900),
        story_points: Some(13.0),
    })
    .await?;
    let resource = format!("team:{}", team.id);
    let rate = json!({"resource":resource,"effective_from":"2026-03-09","minutes":240,"points":3,"hourly_cents":2500});
    let rate_url = format!("{base}/capacity/rates");
    app.post(&rate_url)
        .acting_as(&viewer)
        .json(rate.clone())
        .await
        .assert_forbidden();
    app.post(&rate_url).acting_as(&owner).json(rate).await.assert_redirect();
    let capacity_url = format!("{base}/capacity");
    app.get(&capacity_url)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("capacity.tasks", 2)
        .has_count("capacity.links", 1)
        .equals("capacity.links.0.to", secret.id)
        .equals("capacity.rates.0.cents", 2500);
    app.get(&capacity_url)
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .component("Projects/Capacity")
        .has_count("capacity.tasks", 1)
        .has_count("capacity.links", 0)
        .equals("capacity.tasks.0.id", prepare.id)
        .equals("capacity.tasks.0.team", team.id)
        .equals("capacity.tasks.0.sprint", sprint.id)
        .equals("capacity.tasks.0.points", 5.0)
        .equals("capacity.sprints.0.start", "2026-03-09")
        .equals("capacity.rates.0.points", 3)
        .equals("capacity.rates.0.cents", serde_json::Value::Null)
        .equals("capacity.admin", false);

    let plans = format!("{base}/plans");
    app.post(&plans)
        .acting_as(&owner)
        .json(json!({"name":"Release portfolio"}))
        .await
        .assert_redirect();
    let plan = PortfolioPlan::first_where(
        PortfolioPlan::organization_id.eq(org.id) & PortfolioPlan::name.eq("Release portfolio"),
    )
    .await?
    .unwrap();
    app.post(format!("/projects/{}/plans", second.id))
        .acting_as(&owner)
        .json(json!({"plan_id":plan.id}))
        .await
        .assert_redirect();
    let url = format!("{plans}/{}", plan.id);
    app.get(&url).acting_as(&viewer).await.assert_not_found();
    app.patch(&url)
        .acting_as(&owner)
        .json(json!({"shared":true}))
        .await
        .assert_redirect();
    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("schedule.links", 3);
    app.patch(&url)
        .acting_as(&viewer)
        .json(json!({"shared":false}))
        .await
        .assert_forbidden();
    for (project_id, day) in [(first.id, "2026-03-09"), (second.id, "2026-03-10")] {
        app.patch(format!("/projects/{project_id}/preferences"))
            .acting_as(&viewer)
            .json(json!({"settings":{"daysOff":[day]}}))
            .await
            .assert_ok();
    }
    let page = app.get(&url).acting_as(&viewer).await.assert_inertia();
    page.component("Projects/Timeline")
        .equals("projectContext.preferences.daysOff.0", "2026-03-09")
        .equals("schedule.plan.owner", false)
        .has_count("schedule.tasks", 3)
        .has_count("schedule.links", 1)
        .equals("schedule.links.0.from", prepare.id)
        .equals("schedule.links.0.to", release.id);
    let schedule = &page.page().props["schedule"];
    let other_url = format!("/projects/{}/plans/{}", second.id, plan.id);
    let other_page = app.get(&other_url).acting_as(&viewer).await.assert_inertia();
    other_page.equals("projectContext.preferences.daysOff.0", "2026-03-10");
    assert_eq!(&other_page.page().props["schedule"], schedule);
    let visible = schedule["tasks"].as_array().unwrap();
    assert!(visible.iter().all(|task| task["id"] != secret.id));
    assert!(
        visible
            .iter()
            .all(|task| task["edit"] == false && task["link"] == false)
    );
    let uid_for = |id: u64| visible.iter().position(|task| task["id"] == id).unwrap() + 1;

    let mut document = schedule["engine"]["project"].clone();
    document["anchor"] = json!({"from_start":"2026-03-09T08:00"});
    let mut task = schedule["engine"]["task"].clone();
    task["outline_level"] = json!(1);
    task["duration"] = json!({"minutes":480,"unit":"day","basis":"working","estimated":false});
    let mut tasks: Vec<_> = visible
        .iter()
        .enumerate()
        .map(|(index, issue)| {
            let mut task = task.clone();
            task["uid"] = json!(index + 1);
            task["name"] = issue["key"].clone();
            task["constraint"] =
                json!({"type":"start_no_earlier_than","date":format!("{}T08:00", issue["start"].as_str().unwrap())});
            task
        })
        .collect();
    let edge = &schedule["links"][0];
    let mut dependency = schedule["engine"]["link"].clone();
    dependency["predecessor"] = json!(uid_for(edge["from"].as_u64().unwrap()));
    tasks[uid_for(edge["to"].as_u64().unwrap()) - 1]["predecessors"] = json!([dependency]);
    document["tasks"] = json!(tasks);
    let response = app
        .post(format!("{base}/schedule-preview"))
        .acting_as(&viewer)
        .json(json!({"operation":"schedule","document":document.to_string()}))
        .await
        .assert_ok()
        .json();
    let outcomes = response["tasks"].as_object().unwrap();
    assert_eq!(outcomes[&uid_for(prepare.id).to_string()]["critical"], true);
    let release_outcome = &outcomes[&uid_for(release.id).to_string()];
    assert_eq!(release_outcome["critical"], true);
    assert!(release_outcome["start"].as_str().unwrap().starts_with("2026-03-10"));
    assert_eq!(outcomes[&uid_for(independent.id).to_string()]["critical"], false);
    assert_eq!(Issue::find_or_fail(release.id).await?.start_date, release.start_date);

    app.patch(format!("/projects/{}/share/access", second.id))
        .acting_as(&owner)
        .json(json!({"access_level":"private"}))
        .await
        .assert_ok()
        .assert_json_path("access_level", "private");
    app.get(format!("/projects/{}/timeline", second.id))
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    app.get(&url).acting_as(&viewer).await.assert_not_found();
    Ok(())
}
