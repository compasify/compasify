use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Organization, User};

#[model]
pub struct Group {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    #[default]
    pub is_system: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many]
    pub members: HasMany<GroupMember>,
}

#[model]
pub struct GroupMember {
    pub id: u64,
    pub group_id: u64,
    pub user_id: u64,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub group: BelongsTo<Group>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[factory(Group)]
pub struct GroupFactory;

impl GroupFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Group> {
        create!(Group {
            organization: Organization::factory(),
            name: fake.words(2),
            slug: fake.unique().slug(),
            is_system: false,
        })
    }
}

#[factory(GroupMember)]
pub struct GroupMemberFactory;

impl GroupMemberFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<GroupMember> {
        create!(GroupMember {
            group: Group::factory(),
            user: User::factory(),
            created_at: laravel::now(),
        })
    }
}
