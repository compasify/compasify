use compasify_core::models::User;
use laravel::prelude::*;

use super::organization;
use crate::host::{self, Previews, References};

const MAX_REFERENCES: usize = 40;

#[laravel::input]
#[validate(authenticated)]
pub struct PreviewInput {
    #[serde(default)]
    pub issue_keys: Vec<String>,
    #[serde(default)]
    pub issue_ids: Vec<u64>,
    #[serde(default)]
    pub page_ids: Vec<u64>,
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(mut input): Valid<PreviewInput>,
) -> laravel::Result<Json<Previews>> {
    let org = organization(&mut user).await?;
    input.issue_keys.truncate(MAX_REFERENCES);
    input.issue_ids.truncate(MAX_REFERENCES);
    input.page_ids.truncate(MAX_REFERENCES);
    let wanted = References {
        issue_keys: input.issue_keys.iter().map(|key| key.trim().to_uppercase()).collect(),
        issue_ids: input.issue_ids,
        page_ids: input.page_ids,
    };
    Ok(Json(host::current().previews(&user, org.id, &wanted).await?))
}
