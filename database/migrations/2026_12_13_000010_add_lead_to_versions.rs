use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("versions", |table| {
            table
                .foreign_id("lead_id")
                .nullable()
                .references("users")
                .null_on_delete();
        })
        .await
}
