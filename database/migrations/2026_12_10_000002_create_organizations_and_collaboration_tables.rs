use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("personal_api_tokens", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("name");
            table.string("token_prefix").length(12);
            table.string("token_hash").length(64).unique();
            table.jsonb("scopes").default("[]");
            table.timestamp("last_used_at").nullable();
            table.timestamp("expires_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("organizations", |table| {
            table.id();
            table.string("name");
            table.string("slug").unique();
            table.string("icon_path").nullable();
            table.jsonb("settings").default("{}");
            table
                .foreign_id("created_by")
                .references("users")
                .restrict_on_delete();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("organization_members", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("role").default("member");
            table.timestamp("joined_at").use_current();

            table.unique(["organization_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("organization_invitations", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("email").nullable();
            table.string("role").default("member");
            table.string("token_hash").length(64).unique();
            table.boolean("is_link_invite").default(false);
            table.integer("max_uses").nullable();
            table.integer("use_count").default(0);
            table
                .foreign_id("invited_by")
                .references("users")
                .cascade_on_delete();
            table.timestamp("expires_at");
            table.timestamp("accepted_at").nullable();
            table.timestamp("revoked_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("groups", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.string("slug");
            table.text("description").nullable();
            table.boolean("is_system").default(false);
            table.timestamps();

            table.unique(["organization_id", "slug"]);
        })
        .await?;

    tx.schema()
        .create("group_members", |table| {
            table.id();
            table.foreign_id("group_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.unique(["group_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("teams", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.string("handle");
            table.text("description").nullable();
            table.string("avatar_color").default("#0C66E4");
            table.timestamps();

            table.unique(["organization_id", "handle"]);
        })
        .await?;

    tx.schema()
        .create("team_members", |table| {
            table.id();
            table.foreign_id("team_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("role").default("member");
            table.timestamp("created_at").use_current();

            table.unique(["team_id", "user_id"]);
        })
        .await
}
