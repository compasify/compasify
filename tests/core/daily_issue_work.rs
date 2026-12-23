use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::jobs::RetryIssueNotificationEmail;
use app::listeners::issue_notifications::dispatch_notifications;
use app::mail::IssueNotificationMail;
use app::models::{
    Issue, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, IssueType, Notification,
    NotificationEventType, OrgRole, Organization, OrganizationMember, Project, ProjectRole, ProjectRoleAssignment,
    SecurityMemberType, SubjectType, Team, TeamMember, User, Workflow, WorkflowTransition,
};
use laravel::db;
use laravel::mail;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    owner: User,
    member: User,
    org: Organization,
    project: Project,
    task: IssueType,
}

async fn setup(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().create().await?;
    let mut member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Daily Work Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    update!(member {
        active_organization_id: Some(org.id),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DLY", "name": "Cổng thanh toán", "template": "kanban" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DLY"))
        .await?
        .unwrap();
    let developers =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: developers.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    Ok(Fixture {
        owner,
        member,
        org,
        project,
        task,
    })
}

async fn add_issue(app: &Application, f: &Fixture, mut fields: Value) -> laravel::Result<Issue> {
    fields["issue_type_id"] = json!(f.task.id);
    let created: Value = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(fields)
        .await
        .assert_created()
        .json();
    Issue::find_or_fail(created["id"].as_u64().unwrap()).await
}

/// Hides the issue from everyone but the project owner.
async fn hide_from_member(f: &mut Fixture, issue: &mut Issue) -> laravel::Result<()> {
    let scheme = create!(IssueSecurityScheme {
        organization_id: f.org.id,
        name: "Restricted",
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
        member_id: Some(f.owner.id),
    })
    .await?;
    let project = &mut f.project;
    update!(project {
        issue_security_scheme_id: Some(scheme.id),
    })
    .await?;
    update!(issue {
        security_level_id: Some(level.id),
    })
    .await?;
    Ok(())
}

async fn found_ids(app: &Application, user: &User, query: &str) -> Vec<u64> {
    let result: Value = app
        .get(format!("/search/quick?q={query}"))
        .acting_as(user)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    result["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|issue| issue["id"].as_u64().unwrap())
        .collect()
}

#[laravel::test]
async fn quick_search_finds_an_issue_by_its_redmine_number(app: Application) -> laravel::Result<()> {
    let mut f = setup(&app).await?;
    let mut imported = add_issue(&app, &f, json!({ "summary": "Imported" })).await?;
    let mentions_number = add_issue(&app, &f, json!({ "summary": "Follow-up to 1234" })).await?;

    let (org, owner, issue_id) = (f.org.id as i64, f.owner.id as i64, imported.id as i64);
    let connection = db::query!(
        "INSERT INTO sync_connections (organization_id, provider, instance_fingerprint, can_read, can_write, created_by)
         VALUES ({org}, 'redmine', repeat('a', 64), true, false, {owner}) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    let author = db::query!(
        "INSERT INTO sync_historical_authors (organization_id, connection_id, source_id, display_name)
         VALUES ({org}, {connection}, '7', 'Redmine User') RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    db::query!(
        "INSERT INTO sync_issue_origins (issue_id, connection_id, source_id, author_id)
         VALUES ({issue_id}, {connection}, '1234', {author})"
    )
    .statement()
    .await?;

    for query in ["1234", "%231234"] {
        assert_eq!(found_ids(&app, &f.member, query).await[0], imported.id, "{query}");
    }
    assert_eq!(
        found_ids(&app, &f.member, "1234").await,
        [imported.id, mentions_number.id]
    );
    let native = format!("%23{}", mentions_number.issue_number);
    assert!(found_ids(&app, &f.member, &native).await.contains(&mentions_number.id));

    hide_from_member(&mut f, &mut imported).await?;
    assert_eq!(found_ids(&app, &f.member, "1234").await, [mentions_number.id]);
    assert_eq!(found_ids(&app, &f.owner, "1234").await[0], imported.id);
    Ok(())
}

#[laravel::test]
async fn quick_search_ignores_vietnamese_accents(app: Application) -> laravel::Result<()> {
    let f = setup(&app).await?;
    let login = add_issue(&app, &f, json!({ "summary": "Sửa lỗi Đăng nhập" })).await?;

    for query in ["dang%20nhap", "DANG", "%C4%91%C4%83ng%20nh%E1%BA%ADp", "sua%20loi"] {
        assert_eq!(found_ids(&app, &f.member, query).await, [login.id], "{query}");
    }
    assert!(found_ids(&app, &f.member, "%25").await.is_empty());

    let mut person = User::factory().create().await?;
    update!(person {
        name: "Đỗ Thị Ánh"
    })
    .await?;
    create!(OrganizationMember {
        organization_id: f.org.id,
        user_id: person.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    let result: Value = app
        .get("/search/quick?q=do%20thi%20anh")
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(result["people"][0]["id"], person.id);
    let result: Value = app
        .get("/search/quick?q=cong%20thanh")
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(result["projects"][0]["id"], f.project.id);
    Ok(())
}

#[laravel::test]
async fn forms_read_a_bare_number_as_hours_and_refuse_bad_durations(app: Application) -> laravel::Result<()> {
    let mut f = setup(&app).await?;
    let owner = &mut f.owner;
    update!(owner { locale: "vi" }).await?;

    let refused: Value = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "issue_type_id": f.task.id, "summary": "Bad estimate", "original_estimate": "vài giờ" }))
        .await
        .assert_unprocessable()
        .json();
    assert!(
        refused["errors"]["original_estimate"][0]
            .as_str()
            .unwrap()
            .contains("không hợp lệ")
    );
    assert!(Issue::first_where(Issue::summary.eq("Bad estimate")).await?.is_none());

    let issue = add_issue(&app, &f, json!({ "summary": "Estimated", "original_estimate": "1,5" })).await?;
    assert_eq!(issue.original_estimate_minutes, Some(90));

    let worklogs = format!("/issues/{}/worklogs", issue.id);
    let refused: Value = app
        .post(&worklogs)
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "time_spent": "2", "remaining_estimate": "soon" }))
        .await
        .assert_unprocessable()
        .json();
    assert!(refused["errors"].get("remaining_estimate").is_some());

    app.post(&worklogs)
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "time_spent": "2" }))
        .await
        .assert_successful();
    assert_eq!(Issue::find_or_fail(issue.id).await?.time_spent_minutes, 120);
    Ok(())
}

#[laravel::test]
async fn one_failed_email_does_not_stop_the_other_recipients(app: Application) -> laravel::Result<()> {
    let mut f = setup(&app).await?;
    let _mail = mail::fake();
    let issue = add_issue(&app, &f, json!({ "summary": "Outage", "assignee_id": f.member.id })).await?;
    let mut actor = User::factory().create().await?;
    update!(actor { name: "Actor" }).await?;

    let member = &mut f.member;
    let working_address = member.email.clone();
    update!(member {
        email: "not an address"
    })
    .await?;

    let mailer = mail::fake();
    let jobs = queue::fake().only::<RetryIssueNotificationEmail>();
    dispatch_notifications(
        issue.id,
        actor.id,
        NotificationEventType::IssueCommented,
        "New comment".to_owned(),
        "The service is down".to_owned(),
        &[],
        &[],
    )
    .await?;

    mailer.assert_sent_times::<IssueNotificationMail>(1);
    let owner_email = f.owner.email.clone();
    mailer.assert_sent_where::<IssueNotificationMail>(move |sent| sent.has_to(&owner_email));
    jobs.assert_pushed_times::<RetryIssueNotificationEmail>(1);
    let member_id = f.member.id;
    jobs.assert_pushed_where::<RetryIssueNotificationEmail>(move |job| job.recipient_id == member_id);
    for user_id in [f.owner.id, f.member.id] {
        let received = Notification::query()
            .filter(
                Notification::user_id.eq(user_id)
                    & Notification::issue_id.eq(issue.id)
                    & Notification::title.eq("New comment"),
            )
            .count()
            .await?;
        assert_eq!(received, 1);
    }

    let member = &mut f.member;
    update!(member { email: working_address }).await?;
    let retry = RetryIssueNotificationEmail {
        issue_id: issue.id,
        recipient_id: f.member.id,
        event_type: "issue_commented".to_owned(),
        issue_key: issue.key.clone(),
        title: "New comment".to_owned(),
        actor_name: "Actor".to_owned(),
        body: "The service is down".to_owned(),
        issue_url: format!("/browse/{}", issue.key),
        message_id: None,
        reply_to: None,
        is_vietnamese: false,
    };
    app.job(retry).await.assert_succeeded();
    mailer.assert_sent_times::<IssueNotificationMail>(2);
    Ok(())
}

#[laravel::test]
async fn editing_a_comment_notifies_only_people_it_newly_mentions(app: Application) -> laravel::Result<()> {
    let f = setup(&app).await?;
    let _mail = mail::fake();
    let issue = add_issue(&app, &f, json!({ "summary": "Discuss" })).await?;
    let second = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: f.org.id,
        user_id: second.id,
        role: OrgRole::Admin,
        joined_at: laravel::now(),
    })
    .await?;
    let body = |users: &[&User]| {
        let mentions: Vec<Value> = users
            .iter()
            .map(|user| {
                json!({ "type": "mention", "attrs": { "id": format!("user:{}", user.id), "label": user.name, "type": "user" } })
            })
            .collect();
        json!({ "type": "doc", "content": [{ "type": "paragraph", "content": mentions }] })
    };

    let comment: Value = app
        .post(format!("/issues/{}/comments", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "body_json": body(&[&f.member]) }))
        .await
        .assert_successful()
        .json();
    app.patch(format!("/issues/{}/comments/{}", issue.id, comment["id"]))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "body_json": body(&[&f.member, &second]) }))
        .await
        .assert_ok();

    for user in [&f.member, &second] {
        let mentions = Notification::query()
            .filter(Notification::user_id.eq(user.id) & Notification::event_type.eq("user_mentioned"))
            .count()
            .await?;
        assert_eq!(mentions, 1, "{}", user.name);
    }
    Ok(())
}

#[laravel::test]
async fn board_and_my_tasks_evaluate_conditions_for_each_issue(app: Application) -> laravel::Result<()> {
    let mut f = setup(&app).await?;
    let mine = add_issue(&app, &f, json!({ "summary": "Mine", "assignee_id": f.member.id })).await?;
    let other = add_issue(&app, &f, json!({ "summary": "Theirs", "assignee_id": f.owner.id })).await?;
    let mut hidden = add_issue(&app, &f, json!({ "summary": "Hidden", "assignee_id": f.member.id })).await?;
    hide_from_member(&mut f, &mut hidden).await?;

    let workflow_ids = Workflow::query()
        .filter(Workflow::organization_id.eq(f.org.id))
        .pluck(Workflow::id)
        .await?;
    for mut transition in WorkflowTransition::query()
        .filter(WorkflowTransition::workflow_id.is_in(&workflow_ids))
        .get()
        .await?
    {
        update!(transition {
            conditions: json!([{ "type": "only_assignee" }]),
        })
        .await?;
    }
    let allowed = |issue: &Value| {
        let transitions = issue["available_transitions"].as_array().unwrap();
        assert!(!transitions.is_empty());
        transitions.iter().any(|transition| transition["allowed"] == true)
    };

    let page = app
        .get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.member)
        .await
        .assert_inertia();
    let props = &page.page().props;
    let issues = props["issues"].as_array().unwrap();
    assert_eq!(props["matchingIssueCount"], 2);
    assert_eq!(issues.len(), 2);
    for issue in issues {
        assert_eq!(allowed(issue), issue["id"] == mine.id);
        assert!(issue["id"] == mine.id || issue["id"] == other.id);
    }

    let page = app.get("/my-tasks").acting_as(&f.member).await.assert_inertia();
    let props = &page.page().props;
    assert_eq!(props["totalCount"], 1);
    assert_eq!(props["tasks"][0]["id"], mine.id);
    assert!(allowed(&props["tasks"][0]));
    Ok(())
}

#[laravel::test]
async fn your_work_lists_only_what_belongs_to_the_user(app: Application) -> laravel::Result<()> {
    let mut f = setup(&app).await?;
    let undated = add_issue(&app, &f, json!({ "summary": "Undated", "assignee_id": f.member.id })).await?;
    let overdue = add_issue(
        &app,
        &f,
        json!({ "summary": "Overdue", "assignee_id": f.member.id, "due_date": "2020-01-02" }),
    )
    .await?;
    let _unrelated = add_issue(&app, &f, json!({ "summary": "Unrelated" })).await?;
    let mut hidden = add_issue(&app, &f, json!({ "summary": "Hidden", "assignee_id": f.member.id })).await?;
    hide_from_member(&mut f, &mut hidden).await?;

    let mut own_team = None;
    for name in ["Own team", "Other team"] {
        let team = create!(Team {
            organization_id: f.org.id,
            name,
            handle: name.to_lowercase().replace(' ', "-"),
            avatar_color: "#0C66E4",
        })
        .await?;
        own_team.get_or_insert(team);
    }
    let own_team = own_team.unwrap();
    create!(TeamMember {
        team_id: own_team.id,
        user_id: f.member.id,
    })
    .await?;

    let page = app.get("/your-work").acting_as(&f.member).await.assert_inertia();
    page.component("YourWork/Index")
        .has_count("teams", 1)
        .equals("teams.0.id", own_team.id)
        .equals("assignedTotal", 2)
        .has_count("assignedIssues", 2)
        .equals("assignedIssues.0.id", overdue.id)
        .equals("assignedIssues.0.is_overdue", true)
        .equals("assignedIssues.1.id", undated.id)
        .equals("assignedIssues.1.is_overdue", false)
        .has_count("recentIssues", 2);
    Ok(())
}

#[laravel::test]
async fn people_are_notified_in_their_own_language(app: Application) -> laravel::Result<()> {
    let mut f = setup(&app).await?;
    let mailer = mail::fake();
    let member = &mut f.member;
    update!(member { locale: "vi" }).await?;
    let issue = add_issue(&app, &f, json!({ "summary": "Outage", "assignee_id": f.member.id })).await?;

    app.patch(format!("/issues/{}", issue.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .json(json!({ "summary": "Payment outage" }))
        .await
        .assert_successful();

    let title = Notification::query()
        .filter(Notification::user_id.eq(f.member.id) & Notification::event_type.eq("issue_updated"))
        .first()
        .await?
        .unwrap()
        .title;
    assert_eq!(title, format!("{} đã cập nhật (tiêu đề)", issue.key));
    mailer.assert_sent_where::<IssueNotificationMail>(|sent| sent.mailable().is_vietnamese);
    Ok(())
}
