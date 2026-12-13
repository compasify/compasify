use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("work_leases", |table| {
            table.id();
            table.foreign_id("issue_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("credential_digest").length(64);
            table.timestamp("expires_at");
            table.timestamps();
            table.index(["issue_id", "id"]);
        })
        .await?;
    tx.schema()
        .create("project_memories", |table| {
            table.id();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table
                .foreign_id("author_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("category").length(32);
            table.text("content");
            table.string("source_ref").length(500);
            table.integer("confidence");
            table.integer("version");
            table.string("state").length(24);
            table.boolean("pinned");
            table.timestamp("expires_at").nullable();
            table.timestamps();
            table.index(["project_id", "state"]);
        })
        .await?;
    tx.schema()
        .create("memory_revisions", |table| {
            table.id();
            table
                .foreign_id("project_memory_id")
                .references("project_memories")
                .cascade_on_delete();
            table
                .foreign_id("actor_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.integer("version");
            table.jsonb("snapshot");
            table.timestamps();
            table.unique(["project_memory_id", "version"]);
        })
        .await?;
    Ok(())
}
