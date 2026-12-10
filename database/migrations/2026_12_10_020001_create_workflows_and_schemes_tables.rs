use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("workflows", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.boolean("is_default").default(false);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("workflow_statuses", |table| {
            table.id();
            table
                .foreign_id("workflow_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("status_id")
                .constrained()
                .cascade_on_delete();
            table.integer("pos_x").default(0);
            table.integer("pos_y").default(0);
            table.boolean("is_initial").default(false);

            table.unique(["workflow_id", "status_id"]);
        })
        .await?;

    tx.schema()
        .create("workflow_transitions", |table| {
            table.id();
            table
                .foreign_id("workflow_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("from_status_id")
                .nullable()
                .references("statuses")
                .cascade_on_delete();
            table
                .foreign_id("to_status_id")
                .references("statuses")
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.jsonb("transition_fields").default("[]");
            table.jsonb("conditions").default("[]");
            table.jsonb("validators").default("[]");
            table.jsonb("post_functions").default("[]");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("workflow_schemes", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.boolean("is_default").default(false);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("workflow_scheme_entries", |table| {
            table.id();
            table
                .foreign_id("workflow_scheme_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("issue_type_id")
                .nullable()
                .references("issue_types")
                .cascade_on_delete();
            table
                .foreign_id("workflow_id")
                .constrained()
                .restrict_on_delete();

            table.unique(["workflow_scheme_id", "issue_type_id"]);
        })
        .await?;

    tx.query(
        "CREATE UNIQUE INDEX workflow_scheme_entries_default_unique \
         ON workflow_scheme_entries (workflow_scheme_id) WHERE issue_type_id IS NULL",
    )
    .statement()
    .await?;

    tx.schema()
        .alter("projects", |table| {
            table
                .foreign_id("workflow_scheme_id")
                .nullable()
                .references("workflow_schemes")
                .null_on_delete();
        })
        .await
}
