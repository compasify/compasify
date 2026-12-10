use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{Issue, IssueType, OrganizationPolicy, ProjectCategory, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreProjectCategoryInput {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreIssueTypeInput {
    #[validate(required, max_length(60))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[validate(max_length(40))]
    pub icon: Option<String>,
    #[validate(max_length(24))]
    pub color: Option<String>,
    #[serde(default = "default_hierarchy")]
    pub hierarchy_level: i32,
    #[serde(default)]
    pub is_subtask: bool,
}

fn default_hierarchy() -> i32 {
    1
}

pub async fn store_category(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreProjectCategoryInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let name = input.name.trim().to_owned();
    let exists = ProjectCategory::query()
        .filter(ProjectCategory::organization_id.eq(org.id) & ProjectCategory::name.eq(&name))
        .exists()
        .await?;
    if exists {
        invalid!(name => "A category with this name already exists.");
    }

    create!(ProjectCategory {
        organization_id: org.id,
        name: &name,
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    })
    .await?;

    inertia::flash("toast", format!("Category '{name}' created."))?;
    Ok(Redirect::back())
}

pub async fn destroy_category(
    Authenticated(mut user): Authenticated<User>,
    category: ProjectCategory,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    if category.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    category.delete().await?;
    inertia::flash("toast", "Category deleted.")?;
    Ok(Redirect::back())
}

pub async fn store_issue_type(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreIssueTypeInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let name = input.name.trim().to_owned();
    let slug = name.slug();
    if slug.is_empty() {
        invalid!(name => "Issue type name must contain alphanumeric characters.");
    }
    let exists = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id) & IssueType::slug.eq(&slug))
        .exists()
        .await?;
    if exists {
        invalid!(name => "An issue type with this name already exists.");
    }

    let hierarchy_level = if input.is_subtask {
        0
    } else {
        input.hierarchy_level.clamp(0, 2)
    };

    create!(IssueType {
        organization_id: org.id,
        name: &name,
        slug: &slug,
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        icon: input.icon.as_deref().unwrap_or("bookmark"),
        color: input.color.as_deref().unwrap_or("#0C66E4"),
        hierarchy_level,
        is_subtask: input.is_subtask || hierarchy_level == 0,
        is_system: false,
    })
    .await?;

    inertia::flash("toast", format!("Issue type '{name}' created."))?;
    Ok(Redirect::back())
}

pub async fn destroy_issue_type(
    Authenticated(mut user): Authenticated<User>,
    issue_type: IssueType,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    if issue_type.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    if issue_type.is_system {
        invalid!(issue_type => "System issue types cannot be deleted.");
    }
    let in_use = Issue::query()
        .filter(Issue::issue_type_id.eq(issue_type.id))
        .exists()
        .await?;
    if in_use {
        invalid!(issue_type => "Cannot delete an issue type that is currently used by issues.");
    }

    issue_type.delete().await?;
    inertia::flash("toast", "Issue type deleted.")?;
    Ok(Redirect::back())
}
