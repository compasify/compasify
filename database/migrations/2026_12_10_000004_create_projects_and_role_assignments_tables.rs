use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("projects", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("key").length(16);
            table.string("name");
            table.text("description").nullable();
            table.string("template").default("scrum");
            table
                .foreign_id("lead_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("default_assignee").default("unassigned");
            table.string("avatar_color").default("#0C66E4");
            table.string("avatar_path").nullable();
            table.foreign_id("permission_scheme_id").constrained();
            table.big_integer("issue_counter").default(0);
            table.timestamp("archived_at").nullable();
            table
                .foreign_id("archived_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.unique(["organization_id", "key"]);
        })
        .await?;

    tx.schema()
        .create("project_role_assignments", |table| {
            table.id();
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("project_role_id")
                .constrained()
                .cascade_on_delete();
            table.string("subject_type");
            table.big_integer("subject_id");
            table.timestamps();

            table.unique(["project_id", "project_role_id", "subject_type", "subject_id"]);
            table.index(["subject_type", "subject_id"]);
        })
        .await
}
