use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("page_database_views", |table| {
            table.string("frozen_column_id").nullable();
        })
        .await
}
