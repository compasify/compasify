use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("social_auth_providers", |table| {
            table.id();
            table.string("provider").length(32).unique();
            table.boolean("enabled").default(true);
            table.string("client_id").length(255).nullable();
            table.text("client_secret_encrypted").nullable();
            table.string("redirect_uri").length(500).nullable();
            table.string("tenant").length(128).nullable();
            table.jsonb("allowed_domains").default("[]");
            table.jsonb("allowed_tenants").default("[]");
            table.jsonb("trusted_tenants").default("[]");
            table.string("enterprise_url").length(500).nullable();
            table.timestamps();
        })
        .await?;

    tx.query(
        "INSERT INTO social_auth_providers (provider, enabled, tenant, created_at, updated_at)
         VALUES
           ('google', TRUE, NULL, NOW(), NOW()),
           ('microsoft', TRUE, 'common', NOW(), NOW()),
           ('github', TRUE, NULL, NOW(), NOW())
         ON CONFLICT (provider) DO NOTHING",
    )
    .statement()
    .await?;

    tx.schema()
        .create("user_social_accounts", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("provider").length(32);
            table.string("provider_user_id").length(255);
            table.string("tenant_id").length(128).nullable();
            table.string("account_type").length(32).nullable();
            table.string("email").length(255).nullable();
            table.boolean("email_verified").default(false);
            table.string("nickname").length(255).nullable();
            table.string("avatar_url").length(1000).nullable();
            table.jsonb("raw_profile").default("{}");
            table.timestamp("last_login_at").nullable();
            table.timestamps();

            table.unique(["provider", "provider_user_id"]);
            table.index(["user_id", "provider"]);
        })
        .await?;

    tx.query(
        "INSERT INTO user_social_accounts (user_id, provider, provider_user_id, email, email_verified, created_at, updated_at)
         SELECT id, provider, provider_id, email, (email_verified_at IS NOT NULL), created_at, updated_at
         FROM users
         WHERE provider IS NOT NULL AND provider_id IS NOT NULL
         ON CONFLICT (provider, provider_user_id) DO NOTHING",
    )
    .statement()
    .await?;

    Ok(())
}
