//! Dev provisioning is DDL over a small host-owned profile. No app SQL,
//! identifiers, owner escalation, reuse of a release schema or CASCADE.
use super::*;
use integration_sdk::app_database::{CoreReference, DataType, DatabaseSchema};

pub(super) fn starter(db: &DatabaseSchema) -> bool {
    let [table] = db.tables.as_slice() else {
        return false;
    };
    let [id, issue, title, tail @ ..] = table.columns.as_slice() else {
        return false;
    };
    table.name == "entries"
        && table.primary_key == ["id"]
        && table.foreign_keys.is_empty()
        && table.unique.is_empty()
        && table.indexes.len() == 1
        && table.indexes[0] == ["issue_id", "id"]
        && table.columns.iter().all(|c| c.allowed_values.is_empty())
        && id.name == "id"
        && id.data_type == DataType::Int64
        && !id.nullable
        && id.reference.is_none()
        && issue.name == "issue_id"
        && issue.data_type == DataType::Int64
        && !issue.nullable
        && issue.reference == Some(CoreReference::Issue)
        && title.name == "title"
        && title.data_type == DataType::Text
        && !title.nullable
        && title.reference.is_none()
        && (tail.is_empty()
            || matches!(tail,[c] if c.name=="note" && c.nullable && c.data_type==DataType::Text && c.reference.is_none()))
}

fn schema_name(store: &str, org: i64, app: &str) -> String {
    let key = cpk::digest(format!("compasify:development:v1:{store}:{org}:{app}").as_bytes());
    format!("dev_{}", &key[..40])
}

async fn ddl(sql: String) -> laravel::Result<()> {
    db::default_connection()?
        .query(db::AssertSqlSafe(sql))
        .statement()
        .await?;
    Ok(())
}

async fn create(name: &str, m: &AppManifest) -> laravel::Result<()> {
    let data = m.database.as_ref().or_abort(422)?;
    ddl(format!("CREATE SCHEMA {name}")).await?;
    ddl(format!("REVOKE ALL ON SCHEMA {name} FROM PUBLIC")).await?;
    if starter(data) {
        let extension = if data.tables[0].columns.len() == 4 {
            ", note text"
        } else {
            ""
        };
        ddl(format!(
            "CREATE TABLE {name}.entries(id bigint PRIMARY KEY,issue_id bigint NOT NULL,title text NOT NULL{extension})"
        ))
        .await?;
        ddl(format!("CREATE INDEX by_issue ON {name}.entries(issue_id,id)")).await?;
    } else {
        // Only the host-pinned local Test Cases registration takes this path.
        let version = wasm::test_cases_manifest(m).or_abort(422)?;
        ddl(format!("CREATE TABLE {name}.test_cases(id bigint PRIMARY KEY, issue_id bigint NOT NULL, title text NOT NULL,
            assignee_id bigint, status text NOT NULL CHECK(status IN ('untested','passed','failed','blocked')),position bigint NOT NULL)")).await?;
        ddl(format!(
            "CREATE INDEX by_issue ON {name}.test_cases(issue_id,position,id)"
        ))
        .await?;
        ddl(format!(
            "CREATE INDEX by_assignee ON {name}.test_cases(assignee_id,status,id)"
        ))
        .await?;
        let extra = if version == 2 { ", environment text" } else { "" };
        ddl(format!("CREATE TABLE {name}.test_runs(id bigint PRIMARY KEY,test_case_id bigint NOT NULL REFERENCES {name}.test_cases(id),
            executed_by bigint NOT NULL,result text NOT NULL CHECK(result IN ('passed','failed','blocked')),note text,
            executed_at timestamptz NOT NULL{extra})")).await?;
        ddl(format!("CREATE INDEX by_parent ON {name}.test_runs(test_case_id,id)")).await?;
    }
    Ok(())
}

/// Caller holds the development settings lock. Positive orgs always use
/// unsigned starter schemas; scope 0 is linked native scratch space only.
pub(super) async fn prepare(org: i64, m: &AppManifest, reset: bool) -> laravel::Result<()> {
    let app = &m.id;
    abort_unless(org >= 0 && (!reset || org > 0), 422)?;
    let store = db::query!("SELECT id::text FROM app_package_store WHERE singleton")
        .scalar::<String>()
        .await?
        .or_abort(409)?;
    let name = schema_name(&store, org, app);
    let definition = json!(m.database).to_string();
    let existing = db::query!("SELECT physical FROM app_dev_schemas WHERE org={org} AND app={app} FOR UPDATE")
        .scalar::<String>()
        .await?;
    if let Some(recorded) = existing {
        abort_unless(name == recorded, 409)?;
        db::query!(
            "SELECT 1::bigint FROM pg_namespace n WHERE n.nspname={name} AND pg_get_userbyid(n.nspowner)=current_user"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        if !reset {
            db::query!(
                "SELECT 1::bigint FROM app_dev_schemas WHERE physical={name} AND definition={definition}::text::jsonb"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
            return Ok(());
        }
        // Only a named starter table in this exact, owned development
        // namespace. Unexpected dependencies or objects abort the transaction.
        ddl(format!("DROP TABLE {name}.entries RESTRICT")).await?;
        ddl(format!("DROP SCHEMA {name} RESTRICT")).await?;
        db::query!("DELETE FROM app_dev_schemas WHERE org={org} AND app={app} AND physical={name}")
            .statement()
            .await?;
    }
    if m.database.is_some() {
        create(&name, m).await?;
        db::query!(
            "INSERT INTO app_dev_schemas(physical,app,org,definition)
            VALUES({name},{app},{org},{definition}::text::jsonb)"
        )
        .statement()
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_separate_from_release_native_other_org_and_other_store() {
        let n = schema_name("x", 4, "timesheet");
        assert!(n.starts_with("dev_"));
        for other in [
            schema_name("x", 0, "timesheet"),
            schema_name("x", 5, "timesheet"),
            schema_name("x", 4, "other"),
            schema_name("y", 4, "timesheet"),
        ] {
            assert_ne!(n, other);
        }
    }
}
