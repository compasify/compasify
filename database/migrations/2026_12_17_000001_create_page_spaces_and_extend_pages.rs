use std::collections::{HashMap, HashSet};

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("page_spaces", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.string("key").length(32);
            table.string("name").length(160);
            table.text("description").nullable();
            table.string("kind").length(16).default("workspace");
            table
                .foreign_id("project_id")
                .nullable()
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("home_page_id")
                .nullable()
                .references("pages")
                .null_on_delete();
            table.string("icon_emoji").length(64).nullable();
            table.string("cover_color").length(32).nullable();
            table.boolean("is_default").default(false);
            table.jsonb("sidebar_links").default("[]");
            table.jsonb("settings").default("{}");
            table.foreign_id("created_by_id").references("users");
            table.timestamp("archived_at").nullable();
            table.timestamps();
        })
        .await?;

    for statement in [
        "CREATE UNIQUE INDEX page_spaces_org_key_unique ON page_spaces (organization_id, lower(key))",
        "CREATE UNIQUE INDEX page_spaces_project_unique ON page_spaces (project_id) WHERE project_id IS NOT NULL",
        "CREATE INDEX page_spaces_org_kind_idx ON page_spaces (organization_id, kind) WHERE archived_at IS NULL",
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS space_id BIGINT NULL REFERENCES page_spaces(id) ON DELETE SET NULL",
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS content_type VARCHAR(16) NOT NULL DEFAULT 'page'",
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS published_at TIMESTAMPTZ NULL",
        "CREATE INDEX IF NOT EXISTS pages_space_parent_rank_idx ON pages (space_id, content_type, parent_id, sort_order) WHERE deleted_at IS NULL",
        "CREATE INDEX IF NOT EXISTS pages_space_blog_published_idx ON pages (space_id, published_at DESC, created_at DESC) WHERE content_type = 'blog_post' AND deleted_at IS NULL",
    ] {
        tx.query(statement).statement().await?;
    }

    backfill_spaces_and_pages(tx).await?;

    Ok(())
}

async fn backfill_spaces_and_pages(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let existing_key_rows = tx
        .query("SELECT organization_id, lower(key) AS lower_key FROM page_spaces")
        .select()
        .await?;
    let mut used_keys: HashMap<i64, HashSet<String>> = HashMap::new();
    for row in existing_key_rows {
        let org_id: i64 = row.try_get("organization_id")?;
        let lower_key: String = row.try_get("lower_key")?;
        used_keys.entry(org_id).or_default().insert(lower_key);
    }

    let org_rows = tx
        .query(
            "SELECT o.id, o.name, o.created_by
             FROM organizations o
             WHERE NOT EXISTS (
                 SELECT 1 FROM page_spaces ps
                 WHERE ps.organization_id = o.id
                   AND ps.kind = 'workspace'
                   AND ps.is_default = TRUE
             )
             ORDER BY o.id ASC",
        )
        .select()
        .await?;

    for row in org_rows {
        let org_id: i64 = row.try_get("id")?;
        let org_name: String = row.try_get("name")?;
        let created_by: i64 = row.try_get("created_by")?;

        let org_keys = used_keys.entry(org_id).or_default();
        let key = pick_unique_key(org_keys, "WORKSPACE", &["WORKSPACE-2", "WORKSPACE-3"]);
        let space_name = truncate_chars(&format!("{org_name} Docs"), 160);

        tx.query(
            "INSERT INTO page_spaces
                (organization_id, key, name, kind, is_default, sidebar_links, settings, created_by_id, created_at, updated_at)
             VALUES ($1, $2, $3, 'workspace', TRUE, '[]'::jsonb, '{}'::jsonb, $4, NOW(), NOW())",
        )
        .bind(org_id)
        .bind(key)
        .bind(space_name)
        .bind(created_by)
        .insert()
        .await?;
    }

    let project_rows = tx
        .query(
            "SELECT p.id, p.organization_id, p.key, p.name, COALESCE(p.lead_id, o.created_by) AS owner_id
             FROM projects p
             INNER JOIN organizations o ON o.id = p.organization_id
             WHERE NOT EXISTS (
                 SELECT 1 FROM page_spaces ps WHERE ps.project_id = p.id
             )
             ORDER BY p.id ASC",
        )
        .select()
        .await?;

    for row in project_rows {
        let project_id: i64 = row.try_get("id")?;
        let org_id: i64 = row.try_get("organization_id")?;
        let project_key: String = row.try_get("key")?;
        let project_name: String = row.try_get("name")?;
        let owner_id: i64 = row.try_get("owner_id")?;

        let base = normalize_space_key(&project_key);
        let org_keys = used_keys.entry(org_id).or_default();
        let proj_suffix = with_suffix(&base, "-PROJ", 32);
        let id_suffix = with_suffix(&base, &format!("-{project_id}"), 32);
        let key = pick_unique_key(org_keys, &base, &[&proj_suffix, &id_suffix]);
        let space_name = truncate_chars(&project_name, 160);

        tx.query(
            "INSERT INTO page_spaces
                (organization_id, key, name, kind, project_id, is_default, sidebar_links, settings, created_by_id, created_at, updated_at)
             VALUES ($1, $2, $3, 'project', $4, TRUE, '[]'::jsonb, '{}'::jsonb, $5, NOW(), NOW())
             ON CONFLICT (project_id) WHERE project_id IS NOT NULL DO NOTHING",
        )
        .bind(org_id)
        .bind(key)
        .bind(space_name)
        .bind(project_id)
        .bind(owner_id)
        .insert()
        .await?;
    }

    tx.query(
        "UPDATE pages p
         SET space_id = ps.id
         FROM project_pages pp
         INNER JOIN page_spaces ps ON ps.project_id = pp.project_id
         WHERE p.id = pp.page_id
           AND p.scope = 'project'
           AND p.space_id IS NULL",
    )
    .update()
    .await?;

    tx.query(
        "UPDATE pages p
         SET space_id = ps.id
         FROM page_spaces ps
         WHERE ps.organization_id = p.organization_id
           AND ps.kind = 'workspace'
           AND ps.is_default = TRUE
           AND p.space_id IS NULL",
    )
    .update()
    .await?;

    Ok(())
}

fn normalize_space_key(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().to_uppercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('-');
        }
        if out.len() >= 32 {
            break;
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '_').to_owned();
    if trimmed.is_empty() { "PROJ".to_owned() } else { trimmed }
}

fn with_suffix(base: &str, suffix: &str, max_len: usize) -> String {
    let max_base = max_len.saturating_sub(suffix.len());
    let prefix: String = base.chars().take(max_base).collect();
    format!("{prefix}{suffix}")
}

fn pick_unique_key(used: &mut HashSet<String>, primary: &str, fallbacks: &[&str]) -> String {
    let primary_trimmed = truncate_chars(primary, 32);
    if used.insert(primary_trimmed.to_lowercase()) {
        return primary_trimmed;
    }
    for candidate in fallbacks {
        let trimmed = truncate_chars(candidate, 32);
        if used.insert(trimmed.to_lowercase()) {
            return trimmed;
        }
    }
    let mut counter = 2usize;
    loop {
        let candidate = with_suffix(&primary_trimmed, &format!("-{counter}"), 32);
        if used.insert(candidate.to_lowercase()) {
            return candidate;
        }
        counter += 1;
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}
