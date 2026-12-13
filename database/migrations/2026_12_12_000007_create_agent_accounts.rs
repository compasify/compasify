use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("agent_accounts", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table
                .foreign_id("sponsor_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table
                .foreign_id("sponsor_membership_id")
                .nullable()
                .references("organization_members")
                .null_on_delete();
            table
                .foreign_id("membership_id")
                .nullable()
                .references("organization_members")
                .null_on_delete();
            table
                .foreign_id("assignment_id")
                .nullable()
                .references("project_role_assignments")
                .null_on_delete();
            table
                .foreign_id("token_id")
                .nullable()
                .references("personal_api_tokens")
                .null_on_delete();
            table.jsonb("skills").default("[]");
            table.timestamp("revoked_at").nullable();
            table.timestamps();
            table.unique(["user_id"]);
            table.unique(["token_id"]);
            table.index(["project_id", "revoked_at"]);
        })
        .await?;
    Ok(())
}
