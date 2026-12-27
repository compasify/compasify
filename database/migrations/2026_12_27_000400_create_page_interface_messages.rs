use laravel::db::Transaction;

/// What the people who have an interface design open send one another, kept for a few minutes until
/// everyone has it. The design itself is kept in `page_interfaces`.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("page_interface_messages", |table| {
            table.id();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.string("room");
            table.string("sender");
            table.string("recipient").nullable();
            table.string("kind");
            table.text("body");
            table.timestamp("created_at").use_current();

            table.index(["page_id", "room", "id"]);
        })
        .await
}
