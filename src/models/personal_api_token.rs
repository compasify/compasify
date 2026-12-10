use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::User;

#[model]
pub struct PersonalApiToken {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    pub token_prefix: String,
    #[serde(skip)]
    pub token_hash: String,
    #[default]
    pub scopes: Json<Vec<String>>,
    pub last_used_at: Option<Timestamp>,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[factory(PersonalApiToken)]
pub struct PersonalApiTokenFactory;

impl PersonalApiTokenFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PersonalApiToken> {
        create!(PersonalApiToken {
            user: User::factory(),
            name: fake.words(2),
            token_prefix: "jc_test_1234",
            token_hash: fake.unique().alphanumeric(64),
            scopes: Json(vec!["read".to_owned(), "write".to_owned()]),
        })
    }
}
