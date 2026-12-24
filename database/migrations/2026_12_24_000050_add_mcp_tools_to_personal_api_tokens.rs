use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("personal_api_tokens", |table| {
            table.jsonb("mcp_tools").nullable();
        })
        .await
}
