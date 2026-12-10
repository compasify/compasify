use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("automation_rules", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("project_id")
                .nullable()
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.boolean("is_enabled").default(true);
            table.string("trigger_type").length(64);
            table.jsonb("trigger_config").default("{}");
            table.jsonb("rule_tree").default("{}");
            table.string("webhook_token").length(64).nullable().unique();
            table.foreign_id("actor_user_id").references("users");
            table.timestamp("last_triggered_at").nullable();
            table.timestamps();

            table.index(["organization_id", "trigger_type", "is_enabled"]);
        })
        .await?;

    tx.schema()
        .create("automation_rule_runs", |table| {
            table.id();
            table
                .foreign_id("automation_rule_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("trigger_issue_id")
                .nullable()
                .references("issues")
                .null_on_delete();
            table.string("workflow_run_id").length(36).nullable();
            table.string("status").length(32);
            table.integer("duration_ms").nullable();
            table.integer("attempts").default(1);
            table.jsonb("steps_log").default("[]");
            table.text("error_message").nullable();
            table.timestamp("started_at");
            table.timestamp("finished_at").nullable();

            table.index(["automation_rule_id", "started_at"]);
        })
        .await
}
