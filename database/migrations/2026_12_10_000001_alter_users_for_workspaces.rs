use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("password").nullable().change();
            table.string("avatar_path").nullable();
            table.string("job_title").nullable();
            table.string("department").nullable();
            table.string("timezone").default("UTC");
            table.string("locale").length(10).default("en");
            table.string("theme").length(16).default("system");
            table.string("provider").nullable();
            table.string("provider_id").nullable();
            table.timestamp("suspended_at").nullable();
            table.big_integer("active_organization_id").nullable();

            table.unique(["provider", "provider_id"]);
        })
        .await
}
