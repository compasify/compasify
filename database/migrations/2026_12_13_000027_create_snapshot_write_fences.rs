use laravel::db::{AssertSqlSafe, Transaction};
use std::collections::BTreeMap;

// A normal writer locks its slot FOR SHARE until transaction end. The freezer
// updates the same row (draining those writers), then copies from a fresh
// READ COMMITTED snapshot. A persisted, unclaimed slot permits *no* writes.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE sync_snapshot_slots (
            kind text NOT NULL CHECK(kind IN ('shared','project','connection')),
            target bigint NOT NULL,
            operation_id bigint REFERENCES sync_snapshot_runs(id) ON DELETE RESTRICT,
            writer xid8,
            released_at timestamptz,
            PRIMARY KEY(kind,target),
            CHECK(writer IS NULL OR operation_id IS NOT NULL)
        )",
        "CREATE INDEX sync_snapshot_claims ON sync_snapshot_slots(operation_id) WHERE operation_id IS NOT NULL",
        "CREATE INDEX sync_snapshot_writers ON sync_snapshot_slots(writer) WHERE writer IS NOT NULL",
        "CREATE TABLE sync_snapshot_backup (
            operation_id bigint NOT NULL REFERENCES sync_snapshot_runs(id) ON DELETE RESTRICT,
            kind text NOT NULL, target bigint NOT NULL, relation text NOT NULL, image jsonb NOT NULL
        )",
        "CREATE INDEX sync_snapshot_backup_run ON sync_snapshot_backup(operation_id)",
        "REVOKE ALL ON sync_snapshot_backup FROM PUBLIC",
        "CREATE FUNCTION sync_snapshot_check(k text, t bigint, cascading boolean)
         RETURNS void LANGUAGE plpgsql AS $$
         DECLARE op bigint; owner_xid xid8; last_release timestamptz;
         BEGIN
           SELECT operation_id, writer, released_at INTO op, owner_xid, last_release FROM sync_snapshot_slots
             WHERE kind=k AND target=t FOR SHARE NOWAIT;
           IF NOT FOUND THEN
             IF cascading THEN RETURN; END IF;
             RAISE EXCEPTION 'missing snapshot scope';
           END IF;
           IF (op IS NOT NULL AND owner_xid IS DISTINCT FROM pg_current_xact_id())
             OR (op IS NULL AND last_release >= statement_timestamp())
             OR (op IS NULL AND EXISTS (SELECT FROM sync_snapshot_slots WHERE writer=pg_current_xact_id()))
           THEN RAISE EXCEPTION 'snapshot scope is fenced' USING ERRCODE='55P03'; END IF;
         END $$",
        "CREATE FUNCTION sync_snapshot_root() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           IF TG_OP='INSERT' THEN
             INSERT INTO sync_snapshot_slots(kind,target) VALUES(TG_ARGV[0],NEW.id);
           ELSIF TG_OP='DELETE' THEN
             DELETE FROM sync_snapshot_slots WHERE kind=TG_ARGV[0] AND target=OLD.id AND operation_id IS NULL;
             IF NOT FOUND THEN RAISE EXCEPTION 'invalid snapshot root deletion'; END IF;
           ELSIF OLD.id<>NEW.id THEN
             UPDATE sync_snapshot_slots SET target=NEW.id WHERE kind=TG_ARGV[0] AND target=OLD.id AND operation_id IS NULL;
             IF NOT FOUND THEN RAISE EXCEPTION 'invalid snapshot root update'; END IF;
           END IF;
           RETURN NULL;
         END $$",
        "CREATE FUNCTION sync_snapshot_truncate() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           IF EXISTS(SELECT FROM sync_snapshot_slots WHERE operation_id IS NOT NULL) THEN
             RAISE EXCEPTION 'snapshot scope is fenced';
           END IF;
           IF TG_TABLE_NAME IN ('projects','organizations','sync_connections') THEN
             DELETE FROM sync_snapshot_slots WHERE kind=CASE TG_TABLE_NAME
               WHEN 'projects' THEN 'project' WHEN 'organizations' THEN 'shared' ELSE 'connection' END;
           END IF;
           RETURN NULL;
         END $$",
    ] {
        tx.query(sql).statement().await?;
    }

    let mut coverage = BTreeMap::<&str, Vec<Path>>::new();
    for (kind, table) in [
        ("project", "projects"),
        ("shared", "organizations"),
        ("connection", "sync_connections"),
    ] {
        tx.query(AssertSqlSafe(format!(
            "CREATE TRIGGER snapshot_root AFTER INSERT OR DELETE OR UPDATE OF id
            ON {table} FOR EACH ROW EXECUTE FUNCTION sync_snapshot_root('{kind}')"
        )))
        .statement()
        .await?;
        tx.query(AssertSqlSafe(format!(
            "INSERT INTO sync_snapshot_slots(kind,target) SELECT '{kind}',id FROM {table}"
        )))
        .statement()
        .await?;
        coverage.entry(table).or_default().push(Path::direct(kind, "r.id"));
    }
    for table in [
        "issues",
        "components",
        "versions",
        "sprints",
        "sync_wizard_runs",
        "sync_graph_projects",
        "sync_graph_memberships",
        "project_pages",
    ] {
        coverage
            .entry(table)
            .or_default()
            .push(Path::direct("project", "r.project_id"));
    }
    for table in [
        "comments",
        "issue_activities",
        "issue_watchers",
        "issue_votes",
        "issue_labels",
        "issue_key_redirects",
        "issue_components",
        "issue_fix_versions",
        "issue_affects_versions",
        "issue_status_histories",
        "issue_custom_field_values",
        "sprint_events",
        "attachments",
        "worklogs",
        "sync_graph_issues",
        "sync_graph_values",
        "sync_issue_origins",
        "sync_redmine_issue_redirects",
    ] {
        coverage.entry(table).or_default().push(Path::through(
            "project",
            "p.project_id",
            "issues p",
            "p.id=r.issue_id",
        ));
    }
    for key in ["p.id=r.source_issue_id", "p.id=r.target_issue_id"] {
        coverage
            .entry("issue_links")
            .or_default()
            .push(Path::through("project", "p.project_id", "issues p", key));
    }
    coverage.entry("comment_reactions").or_default().push(Path::through(
        "project",
        "p.project_id",
        "comments c JOIN issues p ON p.id=c.issue_id",
        "c.id=r.comment_id",
    ));

    // Wiki pages may belong to several projects or none. Native custom fields
    // and issue bootstrap defaults are also organization-wide.
    for table in [
        "pages",
        "page_versions",
        "project_pages",
        "page_logs",
        "page_assets",
        "page_comments",
        "page_shares",
        "page_favorites",
        "page_label_assignments",
        "custom_fields",
        "issue_types",
        "statuses",
        "priorities",
        "resolutions",
        "notification_schemes",
        "workflows",
        "workflow_schemes",
    ] {
        coverage
            .entry(table)
            .or_default()
            .push(Path::direct("shared", "r.organization_id"));
    }
    coverage.entry("audit_logs").or_default().push(Path {
        when: "r.category='sync'",
        ..Path::direct("shared", "r.organization_id")
    });
    for (table, parent, key) in [
        ("page_comment_reactions", "page_comments p", "p.id=r.page_comment_id"),
        ("custom_field_contexts", "custom_fields p", "p.id=r.custom_field_id"),
        (
            "notification_scheme_rules",
            "notification_schemes p",
            "p.id=r.notification_scheme_id",
        ),
        ("workflow_statuses", "workflows p", "p.id=r.workflow_id"),
        ("workflow_transitions", "workflows p", "p.id=r.workflow_id"),
        (
            "workflow_scheme_entries",
            "workflow_schemes p",
            "p.id=r.workflow_scheme_id",
        ),
    ] {
        coverage
            .entry(table)
            .or_default()
            .push(Path::through("shared", "p.organization_id", parent, key));
    }
    coverage.entry("sync_graph_blobs").or_default().extend([
        Path {
            when: "r.attachment_id IS NOT NULL",
            ..Path::through(
                "project",
                "p.project_id",
                "attachments a JOIN issues p ON p.id=a.issue_id",
                "a.id=r.attachment_id",
            )
        },
        Path {
            when: "r.asset_id IS NOT NULL",
            ..Path::through("shared", "p.organization_id", "page_assets p", "p.id=r.asset_id")
        },
    ]);

    for table in [
        "sync_mapping_revisions",
        "sync_checkpoints",
        "sync_runs",
        "external_entity_mappings",
        "sync_historical_authors",
        "sync_issue_origins",
        "sync_redmine_connections",
        "sync_redmine_projects",
        "sync_redmine_streams",
        "sync_redmine_inventory",
        "sync_graph_imports",
        "sync_graph_projects",
        "sync_graph_activities",
        "sync_graph_memberships",
        "sync_graph_fields",
        "sync_graph_issues",
        "sync_graph_values",
        "sync_redmine_issue_redirects",
        "sync_relation_effects",
        "sync_relation_reports",
        "sync_graph_content",
        "sync_snapshot_runs",
    ] {
        coverage
            .entry(table)
            .or_default()
            .push(Path::direct("connection", "r.connection_id"));
    }
    for (table, parent, key) in [
        ("sync_item_results", "sync_runs p", "p.id=r.run_id"),
        ("sync_wizard_runs", "sync_runs p", "p.id=r.id"),
        ("sync_wizard_attempts", "sync_runs p", "p.id=r.run_id"),
        ("sync_snapshot_rows", "sync_snapshot_runs p", "p.id=r.operation_id"),
    ] {
        coverage
            .entry(table)
            .or_default()
            .push(Path::through("connection", "p.connection_id", parent, key));
    }

    // Both the trigger and the recovery image use this one static allowlist.
    // No statement here takes table names, predicates or SQL from an import.
    let mut projections = Vec::new();
    let mut required_hooks = Vec::new();
    for (table, paths) in coverage {
        let mut checks = String::new();
        for Path {
            kind,
            key,
            lookup,
            when,
        } in paths
        {
            let (join, resolve) = match lookup {
                None => (String::new(), format!("scope_id := {key};")),
                Some((parent, predicate)) => (
                    if parent.contains(" JOIN ") {
                        format!(" JOIN ({parent}) ON {predicate}")
                    } else {
                        format!(" JOIN {parent} ON {predicate}")
                    },
                    format!("SELECT {key} INTO scope_id FROM {parent} WHERE {predicate} FOR SHARE;"),
                ),
            };
            checks.push_str(&format!(
                "IF {when} THEN {resolve}
                PERFORM sync_snapshot_check('{kind}',scope_id,TG_OP='DELETE' AND pg_trigger_depth()>1);
                END IF;\n"
            ));
            projections.push(format!(
                "SELECT s.operation_id,s.kind,s.target,'{table}'::text AS relation,to_jsonb(r) AS image
                FROM {table} r{join} JOIN sync_snapshot_slots s ON s.kind='{kind}' AND s.target={key}
                WHERE s.operation_id IS NOT NULL AND {when}"
            ));
        }
        let root = matches!(table, "projects" | "organizations" | "sync_connections");
        let events = if root {
            "UPDATE OR DELETE"
        } else {
            "INSERT OR UPDATE OR DELETE"
        };
        for hook in ["snapshot_write", "snapshot_truncate", "snapshot_root"] {
            if hook != "snapshot_root" || root {
                required_hooks.push(format!("('{table}'::regclass,'{hook}')"));
            }
        }
        for sql in [
            format!(
                "CREATE FUNCTION snapshot_guard_{table}() RETURNS trigger LANGUAGE plpgsql AS $$
                DECLARE r {table}%ROWTYPE; scope_id bigint;
                BEGIN
                  IF TG_OP<>'INSERT' THEN r := OLD; {checks} END IF;
                  IF TG_OP='DELETE' THEN RETURN OLD; END IF;
                  r := NEW; {checks}
                  RETURN NEW;
                END $$"
            ),
            format!(
                "CREATE TRIGGER snapshot_write BEFORE {events} ON {table}
                FOR EACH ROW EXECUTE FUNCTION snapshot_guard_{table}()"
            ),
            format!(
                "CREATE TRIGGER snapshot_truncate BEFORE TRUNCATE ON {table}
                FOR EACH STATEMENT EXECUTE FUNCTION sync_snapshot_truncate()"
            ),
        ] {
            tx.query(AssertSqlSafe(sql)).statement().await?;
        }
    }
    tx.query(AssertSqlSafe(format!(
        "CREATE VIEW sync_snapshot_image AS {}",
        projections.join(" UNION ALL ")
    )))
    .statement()
    .await?;
    tx.query(AssertSqlSafe(format!(
        "CREATE VIEW sync_snapshot_ready AS
        SELECT current_setting('session_replication_role') <> 'replica' AND NOT EXISTS(
            SELECT FROM (VALUES {}) AS expected(rel,hook)
            WHERE NOT EXISTS(SELECT FROM pg_trigger t WHERE t.tgrelid=expected.rel
                AND t.tgname=expected.hook AND t.tgenabled IN ('O','A'))
        ) AS guarded",
        required_hooks.join(",")
    )))
    .statement()
    .await?;
    Ok(())
}

// Parent reads take FOR SHARE to serialize a native move with descendant writes.
struct Path {
    kind: &'static str,
    key: &'static str,
    lookup: Option<(&'static str, &'static str)>,
    when: &'static str,
}

impl Path {
    fn direct(kind: &'static str, key: &'static str) -> Self {
        Self {
            kind,
            key,
            lookup: None,
            when: "true",
        }
    }
    fn through(kind: &'static str, key: &'static str, parent: &'static str, predicate: &'static str) -> Self {
        Self {
            lookup: Some((parent, predicate)),
            ..Self::direct(kind, key)
        }
    }
}
