use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("versions", |table| {
            table.text("release_notes").nullable();
        })
        .await
}
