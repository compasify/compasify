use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("issues", |table| {
            table.boolean("is_flagged").default(false);
        })
        .await
}
