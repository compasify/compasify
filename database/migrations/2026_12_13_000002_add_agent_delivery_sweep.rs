use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // A fixed upper bound per pass prevents a busy producer from starving older rows.
    tx.query(
        "CREATE TABLE agent_delivery_sweep (
        singleton boolean PRIMARY KEY CHECK (singleton),
        after_id bigint NOT NULL,
        through_id bigint NOT NULL
    )",
    )
    .statement()
    .await?;
    tx.query("INSERT INTO agent_delivery_sweep VALUES (true, 0, 0)")
        .statement()
        .await?;
    Ok(())
}
