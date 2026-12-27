use laravel::auth::TwoFactorAuthenticatable;
use laravel::hash::Password;

use crate::models::{Organization, OrganizationMember, User};

const RECOVERY_CODE_LETTERS: usize = 10;

/// Accepts codes typed with spaces, with extra dashes or without the dash of a recovery code.
pub fn normalize_code(code: &Password) -> Password {
    let mut normalized: String = code.as_str().chars().filter(char::is_ascii_alphanumeric).collect();
    if normalized.len() == RECOVERY_CODE_LETTERS {
        normalized.insert(RECOVERY_CODE_LETTERS / 2, '-');
    }
    normalized.into()
}

pub fn mask_email(email: &str) -> String {
    let Some((local, domain)) = email.split_once('@') else {
        return "***".to_owned();
    };
    let mut chars = local.chars();
    let first = chars.next().map(|c| c.to_string()).unwrap_or_default();
    if local.chars().count() <= 2 {
        format!("{first}***@{domain}")
    } else {
        let last = local.chars().last().map(|c| c.to_string()).unwrap_or_default();
        format!("{first}***{last}@{domain}")
    }
}

pub async fn user_org_requires_two_factor(user: &User) -> laravel::Result<bool> {
    let org_ids: Vec<u64> = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .pluck(OrganizationMember::organization_id)
        .await?;
    if org_ids.is_empty() {
        return Ok(false);
    }

    Organization::query()
        .filter(Organization::id.is_in(org_ids) & Organization::require_two_factor.eq(true))
        .exists()
        .await
}

pub async fn user_requires_two_factor_setup(user: &User) -> laravel::Result<bool> {
    if user.has_two_factor() {
        return Ok(false);
    }
    user_org_requires_two_factor(user).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_accepted_with_or_without_separators() {
        for (typed, expected) in [
            ("123 456", "123456"),
            ("123-456", "123456"),
            ("abcde-fgh23", "abcde-fgh23"),
            ("abcde fgh23", "abcde-fgh23"),
            ("abcdefgh23", "abcde-fgh23"),
        ] {
            assert_eq!(normalize_code(&typed.into()).as_str(), expected);
        }
    }
}
