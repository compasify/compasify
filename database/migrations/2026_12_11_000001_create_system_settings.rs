use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("system_settings", |table| {
            table.id();
            table.boolean("allow_self_service_organizations").default(false);
        })
        .await?;

    tx.query("INSERT INTO system_settings (id) VALUES (1)")
        .statement()
        .await?;
    Ok(())
}
