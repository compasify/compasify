use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("permission_schemes", |table| {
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
        .create("permission_scheme_grants", |table| {
            table.id();
            table
                .foreign_id("permission_scheme_id")
                .constrained()
                .cascade_on_delete();
            table.string("permission");
            table.string("grantee_type");
            table.big_integer("grantee_id").nullable();
            table.timestamps();

            table.index(["permission_scheme_id", "permission"]);
        })
        .await?;

    tx.schema()
        .create("project_roles", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.boolean("is_system").default(false);
            table.timestamps();

            table.unique(["organization_id", "name"]);
        })
        .await
}
