use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("personal_api_tokens", |table| {
            table.timestamp("disabled_at").nullable();
        })
        .await
}
