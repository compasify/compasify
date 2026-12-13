use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("dev_commit_associations", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.string("repo_name");
            table.string("commit_sha");
            // Keep the original claim after issue purge so another issue cannot acquire it.
            table.big_integer("first_issue_id");
            table.boolean("is_ambiguous").default(false);
            table.unique(["organization_id", "repo_name", "commit_sha"]);
        })
        .await?;

    backfill_commit_associations(tx).await?;

    tx.schema()
        .create("dev_ci_run_associations", |table| {
            table.id();
            table.foreign_id("dev_integration_id").constrained().cascade_on_delete();
            table.string("external_id");
            table.string("repo_name");
            table.string("commit_sha").nullable();
            table.big_integer("first_issue_id").nullable();
            table.boolean("is_quarantined").default(false);
            table.big_integer("ci_attempt").nullable();
            table.string("ci_status").length(48).default("unknown");
            table.boolean("is_verified").default(false);
            table.unique(["dev_integration_id", "external_id"]);
        })
        .await?;
    db::query!(
        tx,
        "INSERT INTO dev_ci_run_associations
            (dev_integration_id, external_id, repo_name, commit_sha, first_issue_id, is_quarantined)
         SELECT dev_integration_id, external_id, repo_name, metadata->>'sha', issue_id, true
         FROM issue_dev_links WHERE kind = 'ci_run'"
    )
    .insert()
    .await?;

    for table_name in ["dev_pipelines", "dev_deployments"] {
        tx.schema()
            .alter(table_name, |table| {
                table
                    .string("issue_association_state")
                    .length(16)
                    .default("quarantined");
                table.string("ci_source").nullable();
                table.big_integer("ci_attempt").nullable();
                // Hide pending reruns without releasing the original issue claim, even on purge.
                table.big_integer("ci_issue_anchor").nullable();
            })
            .await?;
    }
    db::query!(
        tx,
        "CREATE FUNCTION merge_dev_ci_status(previous text, incoming text) RETURNS text
         LANGUAGE SQL IMMUTABLE STRICT AS $$
           SELECT CASE
             WHEN previous = 'conflicting' THEN previous
             WHEN previous IN ('success', 'failed', 'canceled', 'neutral', 'skipped') THEN
               CASE WHEN incoming IN ('success', 'failed', 'canceled', 'neutral', 'skipped')
                         AND incoming <> previous THEN 'conflicting' ELSE previous END
             WHEN incoming IN ('success', 'failed', 'canceled', 'neutral', 'skipped', 'running') THEN incoming
             WHEN previous = 'running' THEN previous
             WHEN incoming = 'pending' OR previous = 'pending' THEN 'pending'
             WHEN incoming = 'completed' OR previous = 'completed' THEN 'completed'
             ELSE 'unknown'
           END
         $$"
    )
    .statement()
    .await?;
    Ok(())
}

pub async fn backfill_commit_associations(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Old upserts overwrote issue IDs, so even a single surviving row cannot prove uniqueness.
    db::query!(
        tx,
        "INSERT INTO dev_commit_associations (organization_id, repo_name, commit_sha, first_issue_id, is_ambiguous)
         SELECT organization_id, repo_name, commit_sha, COALESCE(MIN(issue_id), 0), true
         FROM (
             SELECT integration.organization_id, link.repo_name, link.external_id AS commit_sha, link.issue_id
             FROM issue_dev_links link JOIN dev_integrations integration ON integration.id = link.dev_integration_id
             WHERE link.kind = 'commit'
             UNION ALL
             SELECT integration.organization_id, link.repo_name, link.metadata->>'sha', link.issue_id
             FROM issue_dev_links link JOIN dev_integrations integration ON integration.id = link.dev_integration_id
             WHERE link.kind = 'ci_run'
             UNION ALL
             SELECT organization_id, repo_name, commit_sha, issue_id FROM dev_pipelines
             UNION ALL
             SELECT organization_id, repo_name, commit_sha, issue_id FROM dev_deployments
         ) legacy
         WHERE commit_sha IS NOT NULL AND commit_sha <> ''
         GROUP BY organization_id, repo_name, commit_sha
         ON CONFLICT (organization_id, repo_name, commit_sha) DO NOTHING"
    )
    .insert()
    .await?;
    Ok(())
}
