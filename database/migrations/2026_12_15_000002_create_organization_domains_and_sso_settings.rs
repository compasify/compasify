use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("organization_domains", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.string("domain").length(255);
            table.string("verification_token").length(128);
            table.timestamp("verified_at").nullable();
            table.boolean("sso_enforced").default(false);
            table.timestamps();

            table.unique(["organization_id", "domain"]);
            table.index(["domain"]);
        })
        .await?;

    tx.query(
        "CREATE UNIQUE INDEX IF NOT EXISTS organization_domains_verified_domain_unique
         ON organization_domains (domain)
         WHERE verified_at IS NOT NULL",
    )
    .statement()
    .await?;

    tx.query(
        "ALTER TABLE system_settings
         ADD COLUMN IF NOT EXISTS oidc_login_display_mode VARCHAR(32) NOT NULL DEFAULT 'sso_button'",
    )
    .statement()
    .await?;

    Ok(())
}
