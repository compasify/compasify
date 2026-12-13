use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::validation::Sometimes;

use super::{
    BulkEditPayload, BulkError, BulkOperationKind, BulkTransitionPayload, load_and_authorize_bulk_issues,
    run_bulk_delete, run_bulk_edit, run_bulk_transition, run_bulk_watch,
};
use crate::actions::issues::update::{
    UpdateIssueParams, assign_issue_to_self, update_description_optimistic, update_issue, update_issue_as_user,
    update_issue_from_api, update_issue_from_automation,
};
use crate::actions::organizations::bootstrap::create_organization_with_defaults;
use crate::models::{
    AutomationRule, AutomationRulePolicy, GranteeType, Issue, IssueActivity, IssueType, IssueWatcher, OrgRole,
    OrganizationMember, PermissionScheme, PermissionSchemeGrant, Priority, Project, ProjectPermission, Status, User,
};

#[laravel::test(app = crate::testing::create)]
async fn issue_writes_recheck_contextual_permissions_on_locked_rows() -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let editor = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Bulk Edit Permissions", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: editor.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id))
        .await?
        .unwrap();
    let status = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let transition_target = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();
    let priority = Priority::first_where(Priority::organization_id.eq(org.id))
        .await?
        .unwrap();

    for (index, contextual_permission) in [
        ProjectPermission::BrowseProjects,
        ProjectPermission::EditIssues,
        ProjectPermission::AssignIssues,
    ]
    .into_iter()
    .enumerate()
    {
        let scheme = create!(PermissionScheme {
            organization_id: org.id,
            name: format!("Bulk Edit Scheme {index}"),
        })
        .await?;
        for permission in [
            ProjectPermission::AdministerProjects,
            ProjectPermission::BrowseProjects,
            ProjectPermission::EditIssues,
            ProjectPermission::AssignIssues,
            ProjectPermission::TransitionIssues,
        ] {
            let grantee_type = if permission == contextual_permission {
                GranteeType::Assignee
            } else {
                GranteeType::AnyLoggedIn
            };
            create!(PermissionSchemeGrant {
                permission_scheme_id: scheme.id,
                permission,
                grantee_type,
            })
            .await?;
        }
        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission: ProjectPermission::DeleteIssues,
            grantee_type: GranteeType::Assignee,
        })
        .await?;
        let project = create!(Project {
            organization_id: org.id,
            key: format!("BLK{index}"),
            name: "Bulk Edit Project",
            permission_scheme_id: scheme.id,
        })
        .await?;
        let rule = create!(AutomationRule {
            organization_id: org.id,
            project_id: Some(project.id),
            name: "Contextual authorization",
            trigger_type: "issue_created",
            is_enabled: true,
            actor_user_id: editor.id,
        })
        .await?;
        let mut issues = Vec::new();
        for number in 1..=2_i64 {
            issues.push(
                create!(Issue {
                    organization_id: org.id,
                    project_id: project.id,
                    issue_type_id: issue_type.id,
                    status_id: status.id,
                    priority_id: priority.id,
                    key: format!("{}-{number}", project.key),
                    issue_number: number,
                    summary: "Bulk Edit Candidate",
                    reporter_id: owner.id,
                    assignee_id: Some(editor.id),
                    story_points: Some(1.0),
                })
                .await?,
            );
        }

        let eligible_id = issues[0].id;
        let mut revoked = issues.pop().unwrap();
        let edit = BulkEditPayload {
            assignee_id: Sometimes::Present(Some(owner.id)),
            story_points: Sometimes::Present(Some(5.0)),
            ..Default::default()
        };
        let snapshots = load_and_authorize_bulk_issues(
            &editor,
            org.id,
            &[eligible_id, revoked.id],
            BulkOperationKind::Edit,
            Some(&edit),
        )
        .await
        .expect("both issues initially pass bulk edit authorization");
        let stale = snapshots[1].clone();
        let transition_snapshots = load_and_authorize_bulk_issues(
            &editor,
            org.id,
            &[eligible_id, revoked.id],
            BulkOperationKind::Transition,
            None,
        )
        .await
        .expect("issues initially pass bulk transition authorization");

        update!(revoked { assignee_id: None }).await?;

        let params = || UpdateIssueParams {
            assignee_id: Sometimes::Present(Some(owner.id)),
            summary: Sometimes::Present("Denied change".into()),
            ..Default::default()
        };
        let status = if contextual_permission == ProjectPermission::BrowseProjects {
            404
        } else {
            403
        };
        let web_error = update_issue_as_user(stale.clone(), &editor, params())
            .await
            .unwrap_err();
        let api_error = update_issue_from_api(stale.clone(), &editor, params())
            .await
            .unwrap_err();
        assert_eq!(web_error.status().as_u16(), status, "{contextual_permission:?}");
        assert_eq!(api_error.status().as_u16(), status, "{contextual_permission:?}");
        let automation_params = if contextual_permission == ProjectPermission::AssignIssues {
            UpdateIssueParams {
                assignee_id: Sometimes::Present(Some(owner.id)),
                ..Default::default()
            }
        } else {
            UpdateIssueParams {
                summary: Sometimes::Present("Denied automation edit".into()),
                ..Default::default()
            }
        };
        let automation_error = update_issue_from_automation(rule.id, stale.clone(), &editor, automation_params, 1)
            .await
            .unwrap_err();
        assert_eq!(automation_error.status().as_u16(), status, "{contextual_permission:?}");
        editor.authorize(AutomationRulePolicy::manage, &rule).await?;
        let mut manage = PermissionSchemeGrant::first_where(
            PermissionSchemeGrant::permission_scheme_id.eq(scheme.id)
                & PermissionSchemeGrant::permission.eq(ProjectPermission::AdministerProjects),
        )
        .await?
        .unwrap();
        update!(manage {
            grantee_type: GranteeType::User,
            grantee_id: Some(owner.id)
        })
        .await?;
        let eligible = Issue::find_or_fail(eligible_id).await?;
        editor.authorize(crate::models::IssuePolicy::update, &eligible).await?;
        let denied = update_issue_from_automation(
            rule.id,
            eligible.clone(),
            &editor,
            UpdateIssueParams {
                summary: Sometimes::Present("Denied after losing rule management".into()),
                ..Default::default()
            },
            1,
        )
        .await
        .unwrap_err();
        assert_eq!(denied.status().as_u16(), 403);
        assert_eq!(Issue::find_or_fail(eligible_id).await?.summary, eligible.summary);
        if contextual_permission != ProjectPermission::EditIssues {
            let error = assign_issue_to_self(stale.clone(), &editor).await.unwrap_err();
            assert_eq!(error.status().as_u16(), status);
        }
        if contextual_permission == ProjectPermission::BrowseProjects {
            let (succeeded, failed) = run_bulk_transition(
                &editor,
                transition_snapshots,
                BulkTransitionPayload {
                    transition_id: None,
                    to_status_id: Some(transition_target.id),
                    resolution_id: None,
                    comment: None,
                    fields: Default::default(),
                },
            )
            .await;
            assert_eq!(succeeded, [eligible_id]);
            assert_eq!(Issue::find_or_fail(eligible_id).await?.status_id, transition_target.id);
            assert_eq!(failed.len(), 1);
            assert_eq!(failed[0].issue_id, revoked.id);
            assert!(failed[0].key.is_empty());
            assert_eq!(failed[0].error, "Issue not found.");
            let error = update_description_optimistic(stale.clone(), &editor, None, stale.description_version + 1)
                .await
                .unwrap_err();
            assert_eq!(error.status().as_u16(), 404);
            assert!(matches!(
                run_bulk_watch(&editor, snapshots.clone(), true).await,
                Err(BulkError::NotFound)
            ));
            assert!(
                !IssueWatcher::query()
                    .filter(IssueWatcher::issue_id.eq(eligible_id) & IssueWatcher::user_id.eq(editor.id))
                    .exists()
                    .await?
            );
        }
        if contextual_permission == ProjectPermission::EditIssues {
            assert!(matches!(
                run_bulk_delete(&editor, snapshots.clone()).await,
                Err(BulkError::Forbidden(_))
            ));
        }

        let (succeeded, failed) = run_bulk_edit(&editor, snapshots, edit).await;
        assert_eq!(succeeded, [eligible_id], "{contextual_permission:?}");
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].issue_id, revoked.id);
        if contextual_permission == ProjectPermission::BrowseProjects {
            assert!(failed[0].key.is_empty());
            assert_eq!(failed[0].error, "Issue not found.");
        } else {
            assert_eq!(failed[0].key, revoked.key);
        }
        let eligible = Issue::find_or_fail(eligible_id).await?;
        assert_eq!(eligible.story_points, Some(5.0));
        assert_eq!(eligible.assignee_id, Some(owner.id));
        assert_eq!(eligible.deleted_at, None);
        let unchanged = Issue::find_or_fail(revoked.id).await?;
        assert_eq!(unchanged.summary, "Bulk Edit Candidate");
        assert_eq!(unchanged.status_id, stale.status_id);
        assert_eq!(unchanged.story_points, Some(1.0));
        assert_eq!(unchanged.assignee_id, None);
        assert_eq!(unchanged.deleted_at, None);
        assert!(
            !IssueActivity::query()
                .filter(IssueActivity::issue_id.eq(revoked.id))
                .exists()
                .await?
        );
        if contextual_permission == ProjectPermission::EditIssues {
            let internal = update_issue(
                stale,
                &editor,
                UpdateIssueParams {
                    summary: Sometimes::Present("Internal automation change".into()),
                    ..Default::default()
                },
                1,
            )
            .await?;
            assert_eq!(internal.summary, "Internal automation change");
            let assigned = assign_issue_to_self(internal, &editor).await?;
            assert_eq!(assigned.assignee_id, Some(editor.id));
        }
    }
    Ok(())
}
