use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sprints", |table| {
            table.id();
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("goal").nullable();
            table.string("state").default("future");
            table.integer("position").default(0);
            table.timestamp("start_date").nullable();
            table.timestamp("end_date").nullable();
            table.timestamp("started_at").nullable();
            table.timestamp("closed_at").nullable();
            table
                .foreign_id("completed_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.index(["project_id", "state"]);
        })
        .await?;

    tx.schema()
        .create("sprint_events", |table| {
            table.id();
            table
                .foreign_id("sprint_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table.string("event_type");
            table.double("story_points").nullable();
            table.timestamp("occurred_at").use_current();

            table.index(["sprint_id", "occurred_at"]);
        })
        .await?;

    tx.schema()
        .alter("issues", |table| {
            table
                .foreign_id("sprint_id")
                .nullable()
                .references("sprints")
                .null_on_delete();

            table.index(["sprint_id", "rank"]);
        })
        .await?;

    tx.schema()
        .create("boards", |table| {
            table.id();
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.string("board_type").default("scrum");
            table.string("swimlane_by").default("none");
            table.jsonb("swimlane_queries").default("[]");
            table.jsonb("card_layout").default("{}");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("board_columns", |table| {
            table.id();
            table
                .foreign_id("board_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.integer("position").default(0);
            table.integer("min_wip").nullable();
            table.integer("max_wip").nullable();
            table.jsonb("status_ids").default("[]");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("board_quick_filters", |table| {
            table.id();
            table
                .foreign_id("board_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.jsonb("filter_spec").default("{}");
            table.text("jql").nullable();
            table.integer("position").default(0);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("issue_status_histories", |table| {
            table.id();
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("from_status_id")
                .nullable()
                .references("statuses")
                .null_on_delete();
            table
                .foreign_id("to_status_id")
                .references("statuses")
                .cascade_on_delete();
            table.timestamp("entered_at").use_current();
            table.timestamp("exited_at").nullable();
            table.big_integer("duration_seconds").nullable();

            table.index(["issue_id", "entered_at"]);
            table.index(["to_status_id", "entered_at"]);
        })
        .await
}
