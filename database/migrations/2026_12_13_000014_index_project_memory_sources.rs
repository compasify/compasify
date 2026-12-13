use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("project_memories", |table| {
            table.index(["project_id", "source_ref"]);
        })
        .await
}
