use std::collections::HashMap;

use cql::{
    AutocompleteCustomField, AutocompleteSchema, ComparisonOp, CqlContext, CqlError, CqlParam, CustomFieldMeta,
    CustomFieldType, Expr, FieldRef, OrderDirection, SuggestionKind, TokenKind, compile, compile_cql_with_offset,
    compile_with_offset, parse_cql, suggest, tokenize,
};
use jiff::Timestamp;
use serde_json::json;

#[test]
fn agent_search_cannot_test_redacted_fields_through_filters_history_or_sorting() {
    let mut ctx = sample_ctx();
    for field in ["description", "text"] {
        let sql = compile(&format!("{field} ~ \"marker\""), &ctx).unwrap().where_sql;
        assert!(sql.contains("description_text") || sql.contains("fts_vector"));
    }
    ctx.restrict_redacted_fields = true;
    for query in [
        "description ~ \"marker\"",
        "DeScrIPTion !~ \"marker\"",
        "\"TEXT\" = \"marker\"",
        "text != \"marker\"",
        "text !~ \"marker\"",
        "description IS EMPTY",
        "description IS NOT EMPTY",
        "description IN (\"one\", \"two\")",
        "text NOT IN (\"one\", \"two\")",
        "NOT (project = ORION OR (status = Done AND text ~ \"marker\"))",
        "description WAS \"marker\"",
        "text CHANGED",
        "ORDER BY description",
        "ORDER BY text",
        "cf[123] ~ \"marker\"",
        "cf[99999] IS NOT EMPTY",
        "ORDER BY \"ARR\"",
        "\"ARR\" = 5",
    ] {
        assert!(
            matches!(compile(query, &ctx), Err(CqlError::InvalidValue { .. })),
            "{query}: {:?}",
            compile(query, &ctx)
        );
    }
    let safe = compile(
        "summary ~ \"description\" AND assignee = currentUser() ORDER BY id",
        &ctx,
    )
    .unwrap();
    assert!(!safe.where_sql.contains("description_text") && !safe.where_sql.contains("fts_vector"));
}

#[test]
fn restricted_user_operands_never_reach_directory_or_sql_fallbacks() {
    let mut ctx = sample_ctx();
    ctx.users.insert("known@example.org".into(), 23);
    assert!(
        compile("reporter = \"unknown@example.org\"", &ctx)
            .unwrap()
            .where_sql
            .contains("u.email")
    );
    ctx.restrict_user_operands = true;
    for (id, field_type) in [
        (501, CustomFieldType::UserPicker),
        (502, CustomFieldType::MultiUserPicker),
    ] {
        ctx.custom_fields.insert(
            format!("cf[{id}]"),
            CustomFieldMeta {
                id,
                name: format!("people{id}"),
                field_key: format!("people{id}"),
                field_type,
            },
        );
    }
    for query in [
        "reporter = \"known@example.org\"",
        "assignee != \"unknown@example.org\"",
        "NOT (project = ORION OR (watchers IN (10, \"hidden@example.org\") AND voters != 12))",
        "voter NOT IN (currentUser(), \"hidden@example.org\")",
        "assignee IN membersOf(\"qa\")",
        "assignee WAS \"hidden@example.org\"",
        "status CHANGED BY \"hidden@example.org\"",
        "assignee CHANGED FROM 10 TO \"hidden@example.org\"",
        "cf[501] = \"known@example.org\"",
        "cf[502] != \"hidden@example.org\"",
        "reporter = \"+23\"",
        "watcher = \"9223372036854775808\"",
        "reporter = currentUser(\"bad\")",
        "assignee = Alice",
    ] {
        assert!(
            matches!(compile(query, &ctx), Err(CqlError::InvalidValue { .. })),
            "{query}: {:?}",
            compile(query, &ctx)
        );
    }
    assert!(matches!(
        compile("cf[501] ~ \"hidden\"", &ctx),
        Err(CqlError::UnsupportedOperator { .. })
    ));
    for query in [
        "reporter = \"23\" AND (assignee = currentUser() OR assignee IS EMPTY)",
        "watcher IN (10, 12) AND voter != currentUser()",
        "status CHANGED BY currentUser()",
        "summary ~ \"unknown@example.org\"",
        "cf[502] = 12",
    ] {
        let result = compile(query, &ctx).unwrap();
        assert!(!result.where_sql.contains("u.email"));
    }
}

fn sample_ctx() -> CqlContext {
    let mut groups = HashMap::new();
    groups.insert("developers".into(), vec![10, 11]);
    groups.insert("qa".into(), vec![20, 21, 22]);
    groups.insert("empty-group".into(), vec![]);

    let mut statuses = HashMap::new();
    statuses.insert("To Do".into(), 1);
    statuses.insert("In Progress".into(), 2);
    statuses.insert("Done".into(), 3);

    let mut priorities = HashMap::new();
    priorities.insert("Highest".into(), 1);
    priorities.insert("High".into(), 2);
    priorities.insert("Medium".into(), 3);
    priorities.insert("Low".into(), 4);

    let mut issue_types = HashMap::new();
    issue_types.insert("Epic".into(), 1);
    issue_types.insert("Story".into(), 2);
    issue_types.insert("Bug".into(), 3);
    issue_types.insert("Task".into(), 4);

    let mut resolutions = HashMap::new();
    resolutions.insert("Done".into(), 1);
    resolutions.insert("Won't Do".into(), 2);

    let mut projects = HashMap::new();
    projects.insert("ORION".into(), 100);
    projects.insert("Orion Platform".into(), 100);
    projects.insert("APP".into(), 101);

    let mut users = HashMap::new();
    users.insert("alice@example.com".into(), 10);
    users.insert("Alice".into(), 10);
    users.insert("bob@example.com".into(), 11);

    let mut teams = HashMap::new();
    teams.insert("team-backend".into(), 300);

    let mut labels = HashMap::new();
    labels.insert("security".into(), 400);
    labels.insert("urgent".into(), 401);

    let mut components = HashMap::new();
    components.insert("API".into(), 500);

    let mut versions = HashMap::new();
    versions.insert("v1.0".into(), 600);

    let mut custom_fields = HashMap::new();
    custom_fields.insert(
        "cf[123]".into(),
        CustomFieldMeta {
            id: 123,
            name: "Customer Tier".into(),
            field_key: "customer_tier".into(),
            field_type: CustomFieldType::SingleSelect,
        },
    );
    custom_fields.insert(
        "cf[124]".into(),
        CustomFieldMeta {
            id: 124,
            name: "ARR".into(),
            field_key: "arr".into(),
            field_type: CustomFieldType::Number,
        },
    );
    custom_fields.insert(
        "cf[125]".into(),
        CustomFieldMeta {
            id: 125,
            name: "Target Release Date".into(),
            field_key: "target_release_date".into(),
            field_type: CustomFieldType::Date,
        },
    );
    custom_fields.insert(
        "cf[126]".into(),
        CustomFieldMeta {
            id: 126,
            name: "Regions".into(),
            field_key: "regions".into(),
            field_type: CustomFieldType::MultiSelect,
        },
    );

    CqlContext {
        organization_id: 1,
        current_user_id: 10,
        now: "2026-12-10T15:30:00Z".parse::<Timestamp>().unwrap(),
        groups,
        open_sprint_ids: vec![50, 51],
        future_sprint_ids: vec![52],
        closed_sprint_ids: vec![48, 49],
        statuses,
        priorities,
        issue_types,
        resolutions,
        projects,
        users,
        teams,
        labels,
        components,
        versions,
        custom_fields,
        ..Default::default()
    }
}

fn sample_schema() -> AutocompleteSchema {
    AutocompleteSchema {
        projects: vec!["ORION".into(), "APP".into()],
        statuses: vec!["To Do".into(), "In Progress".into(), "Done".into()],
        priorities: vec!["Highest".into(), "High".into(), "Medium".into(), "Low".into()],
        issue_types: vec!["Epic".into(), "Story".into(), "Bug".into(), "Task".into()],
        users: vec!["Alice".into(), "Bob".into()],
        sprints: vec!["Sprint 1".into(), "Sprint 2".into()],
        groups: vec!["developers".into(), "qa".into()],
        labels: vec!["security".into(), "urgent".into()],
        custom_fields: vec![AutocompleteCustomField {
            id: 123,
            name: "Customer Tier".into(),
            field_key: "customer_tier".into(),
            field_type: CustomFieldType::SingleSelect,
            options: vec!["Enterprise".into(), "Pro".into(), "Free".into()],
        }],
        ..Default::default()
    }
}

#[test]
fn lexer_tokenizes_all_constructs_with_spans() {
    let input = "cf[123] = \"Tier \\\"A\\\"\"\nAND created >= -7d AND storyPoints > 3.5";
    let tokens = tokenize(input).unwrap();
    assert_eq!(tokens[0].kind, TokenKind::CustomField(123));
    assert_eq!((tokens[0].span.line, tokens[0].span.column), (1, 1));
    assert_eq!(tokens[1].kind, TokenKind::Eq);
    assert_eq!(tokens[2].kind, TokenKind::String("Tier \"A\"".into()));
    assert_eq!((tokens[3].span.line, tokens[3].span.column), (2, 1)); // AND on line 2
    assert_eq!(tokens[6].kind, TokenKind::Duration("-7d".into()));
    assert_eq!(tokens[10].kind, TokenKind::Float(3.5));
}

#[test]
fn lexer_reports_accurate_error_spans() {
    let err = tokenize("status = \"To Do\"\nAND summary ~ \"unterminated").unwrap_err();
    assert_eq!(
        err,
        CqlError::Syntax {
            line: 2,
            column: 15,
            message: "Unterminated string literal".into(),
        }
    );

    let err_cf = tokenize("cf[abc] = 1").unwrap_err();
    assert!(matches!(err_cf, CqlError::Syntax { line: 1, column: 1, .. }));

    let err_bang = tokenize("status ! Done").unwrap_err();
    assert!(matches!(err_bang, CqlError::Syntax { line: 1, column: 8, .. }));
}

#[test]
fn parser_enforces_operator_precedence_and_parentheses() {
    let q = parse_cql("status = \"To Do\" OR priority = High AND NOT assignee IS EMPTY").unwrap();
    // Expect Or(status = "To Do", And(priority = High, Not(IsEmpty(assignee))))
    match q.filter.unwrap() {
        Expr::Or(left, right) => {
            assert!(matches!(
                *left,
                Expr::Comparison {
                    op: ComparisonOp::Eq,
                    ..
                }
            ));
            match *right {
                Expr::And(a, b) => {
                    assert!(matches!(*a, Expr::Comparison { .. }));
                    assert!(matches!(*b, Expr::Not(_)));
                }
                other => panic!("Expected And on RHS, got {other:?}"),
            }
        }
        other => panic!("Expected Or at root, got {other:?}"),
    }

    let q2 = parse_cql("(status = \"To Do\" OR status = \"In Progress\") AND project = ORION").unwrap();
    assert!(matches!(q2.filter.unwrap(), Expr::And(_, _)));
}

#[test]
fn parser_supports_empty_and_order_by_only_queries() {
    let empty = parse_cql("   ").unwrap();
    assert!(empty.filter.is_none());
    assert!(empty.order_by.is_empty());

    let ordered = parse_cql("ORDER BY priority DESC, cf[124] ASC, created").unwrap();
    assert!(ordered.filter.is_none());
    assert_eq!(ordered.order_by.len(), 3);
    assert_eq!(ordered.order_by[0].direction, OrderDirection::Desc);
    assert_eq!(ordered.order_by[1].field, FieldRef::CustomField(124));
    assert_eq!(ordered.order_by[1].direction, OrderDirection::Asc);
    assert_eq!(ordered.order_by[2].direction, OrderDirection::Asc);
}

#[test]
fn parser_rejects_invalid_syntax_with_line_column() {
    let err = parse_cql("status IN ()").unwrap_err();
    assert!(matches!(
        err,
        CqlError::Syntax {
            line: 1,
            column: 11,
            ..
        }
    ));

    let err2 = parse_cql("status = Done extra_token").unwrap_err();
    assert!(matches!(
        err2,
        CqlError::Syntax {
            line: 1,
            column: 15,
            ..
        }
    ));
}

#[test]
fn compiler_supports_standard_fields_and_bind_offset() {
    let ctx = sample_ctx();
    let q = parse_cql(
        "project = ORION AND status IN (\"To Do\", \"In Progress\") AND priority != Low AND issuetype = Bug AND resolution IS EMPTY ORDER BY priority DESC, created ASC",
    )
    .unwrap();

    let compiled = compile_cql_with_offset(&q, &ctx, 3).unwrap();
    assert!(compiled.where_sql.contains("i.project_id = $3"));
    assert!(compiled.where_sql.contains("i.status_id = $4"));
    assert!(compiled.where_sql.contains("i.status_id = $5"));
    assert!(compiled.where_sql.contains("i.priority_id <> $6"));
    assert!(compiled.where_sql.contains("i.issue_type_id = $7"));
    assert!(compiled.where_sql.contains("i.resolution_id IS NULL"));
    assert_eq!(
        compiled.params,
        vec![
            CqlParam::U64(100),
            CqlParam::U64(1),
            CqlParam::U64(2),
            CqlParam::U64(4),
            CqlParam::U64(3),
        ]
    );
    assert_eq!(
        compiled.order_by_sql,
        "(SELECT p.rank FROM priorities p WHERE p.id = i.priority_id) DESC NULLS LAST, i.created_at ASC NULLS LAST"
    );
}

#[test]
fn compiler_supports_multiple_members_of_and_sprint_functions() {
    let ctx = sample_ctx();
    let compiled = compile(
        "assignee IN (currentUser(), membersOf(\"developers\"), membersOf(\"qa\")) AND sprint IN (openSprints(), futureSprints()) AND reporter != membersOf(\"empty-group\")",
        &ctx,
    )
    .unwrap();

    assert!(compiled.where_sql.contains("i.assignee_id = $1"));
    assert!(compiled.where_sql.contains("i.assignee_id IN ($2, $3)"));
    assert!(compiled.where_sql.contains("i.assignee_id IN ($4, $5, $6)"));
    assert!(compiled.where_sql.contains("i.sprint_id IN ($7, $8)"));
    assert!(compiled.where_sql.contains("i.sprint_id = $9"));
    assert!(compiled.where_sql.contains("TRUE")); // != empty group
    assert_eq!(
        compiled.params,
        vec![
            CqlParam::U64(10),
            CqlParam::U64(10),
            CqlParam::U64(11),
            CqlParam::U64(20),
            CqlParam::U64(21),
            CqlParam::U64(22),
            CqlParam::U64(50),
            CqlParam::U64(51),
            CqlParam::U64(52),
        ]
    );
}

#[test]
fn compiler_supports_relative_durations_and_time_functions() {
    let ctx = sample_ctx();
    let compiled = compile(
        "created >= -7d AND updated <= now(\"+2w\") AND created >= startOfDay(\"-1d\") AND updated <= endOfDay() AND created >= startOfWeek() AND updated <= endOfMonth() AND duedate >= 2026-12-15",
        &ctx,
    )
    .unwrap();

    assert_eq!(compiled.params.len(), 7);
    assert_eq!(
        compiled.params[0],
        CqlParam::Timestamp("2026-12-03T15:30:00Z".parse().unwrap())
    );
    assert_eq!(
        compiled.params[1],
        CqlParam::Timestamp("2026-12-24T15:30:00Z".parse().unwrap())
    );
    assert_eq!(
        compiled.params[2],
        CqlParam::Timestamp("2026-12-09T00:00:00Z".parse().unwrap())
    );
    assert_eq!(
        compiled.params[3],
        CqlParam::Timestamp("2026-12-10T23:59:59.999999999Z".parse().unwrap())
    );
    // 2026-12-10 is Thursday -> Monday is 2026-12-07
    assert_eq!(
        compiled.params[4],
        CqlParam::Timestamp("2026-12-07T00:00:00Z".parse().unwrap())
    );
    assert_eq!(
        compiled.params[5],
        CqlParam::Timestamp("2026-12-31T23:59:59.999999999Z".parse().unwrap())
    );
    assert_eq!(compiled.params[6], CqlParam::Date("2026-12-15".parse().unwrap()));
}

#[test]
fn compiler_supports_fts_and_escaped_trigram_like() {
    let ctx = sample_ctx();
    let compiled = compile("text ~ \"login bug\" AND summary !~ \"100%_test\\\\path\"", &ctx).unwrap();

    assert!(
        compiled
            .where_sql
            .contains("i.fts_vector @@ websearch_to_tsquery('english', $1)")
    );
    assert!(compiled.where_sql.contains("i.summary ILIKE $2 ESCAPE '\\'"));
    assert!(compiled.where_sql.contains("i.summary NOT ILIKE $3 ESCAPE '\\'"));
    assert_eq!(compiled.params[0], CqlParam::Str("login bug".into()));
    assert_eq!(compiled.params[1], CqlParam::Str("%login bug%".into()));
    assert_eq!(compiled.params[2], CqlParam::Str("%100\\%\\_test\\\\path%".into()));
}

#[test]
fn compiler_supports_was_and_changed_history_operators() {
    let ctx = sample_ctx();
    let compiled = compile(
        "status WAS \"To Do\" BY currentUser() DURING (\"2026-12-01\", \"2026-12-10\") AND status CHANGED FROM \"To Do\" TO \"In Progress\" AFTER -7d AND status WAS NOT \"Done\"",
        &ctx,
    )
    .unwrap();

    assert!(
        compiled
            .where_sql
            .contains("EXISTS (SELECT 1 FROM issue_activities a WHERE a.issue_id = i.id AND a.field_name = $1")
    );
    assert!(compiled.where_sql.contains("a.action <> 'created'"));
    assert!(
        compiled
            .where_sql
            .contains("NOT EXISTS (SELECT 1 FROM issue_activities a")
    );
    assert_eq!(compiled.params[0], CqlParam::Str("status_id".into()));
    assert_eq!(compiled.params[1], CqlParam::Json(json!(1)));
    assert_eq!(compiled.params[2], CqlParam::Json(json!(1)));
    assert_eq!(compiled.params[3], CqlParam::U64(10));
}

#[test]
fn compiler_supports_custom_fields_and_junction_tables() {
    let ctx = sample_ctx();
    let compiled = compile(
        "cf[123] = \"Enterprise\" AND \"ARR\" >= 50000 AND cf[125] < \"2027-01-01T00:00:00Z\" AND cf[126] = \"APAC\" AND labels = security AND component = API AND fixVersion = \"v1.0\" AND cf[999] IS NOT EMPTY ORDER BY cf[124] DESC",
        &ctx,
    )
    .unwrap();

    assert!(compiled.where_sql.contains("i.custom_fields @> $1"));
    assert_eq!(compiled.params[0], CqlParam::Json(json!({"cf_123": "Enterprise"})));
    assert!(
        compiled
            .where_sql
            .contains("cfv.custom_field_id = $2 AND cfv.value_number >= $3")
    );
    assert!(
        compiled
            .where_sql
            .contains("cfv.custom_field_id = $4 AND cfv.value_date < $5")
    );
    assert!(compiled.where_sql.contains("i.custom_fields @> $6"));
    assert_eq!(compiled.params[5], CqlParam::Json(json!({"cf_126": ["APAC"]})));
    assert!(compiled.where_sql.contains("FROM issue_labels il"));
    assert!(compiled.where_sql.contains("FROM issue_components ic"));
    assert!(compiled.where_sql.contains("FROM issue_fix_versions ifv"));
    assert!(
        compiled
            .order_by_sql
            .contains("cfv.value_number FROM issue_custom_field_values cfv")
    );
}

#[test]
fn compiler_neutralizes_all_sql_injection_payloads() {
    let ctx = sample_ctx();

    // 1. Payloads in string literals are strictly bound as parameters, never interpolated
    let payloads = [
        "summary ~ \"'; DROP TABLE issues; --\"",
        "text ~ \"' OR '1'='1' --\"",
        "status = \"To Do' UNION SELECT password FROM users --\"",
        "project = \"ORION'; DELETE FROM organizations; --\"",
        "assignee = \"admin@x.com' OR 1=1 --\"",
        "labels = \"bug'); DROP TABLE issue_labels; --\"",
        "cf[123] = \"x'; TRUNCATE issues; --\"",
        "assignee IN membersOf(\"admins' OR '1'='1\")",
    ];

    for cql in payloads {
        let compiled = compile_with_offset(cql, &ctx, 2).unwrap();
        let upper_sql = compiled.where_sql.to_ascii_uppercase();
        assert!(
            !upper_sql.contains("DROP TABLE"),
            "SQL injection leaked into SQL for {cql}: {}",
            compiled.where_sql
        );
        assert!(
            !upper_sql.contains("UNION SELECT"),
            "SQL injection leaked into SQL for {cql}: {}",
            compiled.where_sql
        );
        assert!(
            !upper_sql.contains("DELETE FROM"),
            "SQL injection leaked into SQL for {cql}: {}",
            compiled.where_sql
        );
        assert!(
            !upper_sql.contains("TRUNCATE"),
            "SQL injection leaked into SQL for {cql}: {}",
            compiled.where_sql
        );
        assert!(
            !upper_sql.contains("1=1"),
            "SQL injection leaked into SQL for {cql}: {}",
            compiled.where_sql
        );
        assert!(!compiled.where_sql.contains("$1"));
    }

    // 2. Injection attempts in field names or ORDER BY are strictly rejected
    assert!(matches!(
        compile("evil_column = 1", &ctx),
        Err(CqlError::UnknownField { .. })
    ));
    assert!(matches!(
        compile("status = \"To Do\" ORDER BY \"(SELECT 1 FROM users)\" DESC", &ctx),
        Err(CqlError::UnknownField { .. })
    ));
    assert!(matches!(
        compile("cf[1; DROP TABLE issues] = 1", &ctx),
        Err(CqlError::Syntax { .. })
    ));
}

#[test]
fn autocomplete_provides_context_aware_suggestions() {
    let schema = sample_schema();

    // 1. Start of query -> fields
    let s1 = suggest("", 0, &schema);
    assert!(
        s1.iter()
            .any(|s| s.label == "status" && s.kind == SuggestionKind::Field)
    );
    assert!(s1.iter().any(|s| s.label == "NOT" && s.kind == SuggestionKind::Keyword));

    // 2. Field operator suggestions depend on field type
    let s_status_ops = suggest("status ", 7, &schema);
    assert!(s_status_ops.iter().any(|s| s.label == "WAS"));
    assert!(s_status_ops.iter().any(|s| s.label == "CHANGED"));
    assert!(!s_status_ops.iter().any(|s| s.label == "~"));

    let s_date_ops = suggest("created ", 8, &schema);
    assert!(s_date_ops.iter().any(|s| s.label == ">="));
    assert!(!s_date_ops.iter().any(|s| s.label == "WAS"));

    let s_text_ops = suggest("summary ", 8, &schema);
    assert!(s_text_ops.iter().any(|s| s.label == "~"));
    assert!(!s_text_ops.iter().any(|s| s.label == ">="));

    // 3. Value suggestions for enum, user, sprint, date, and IN list
    let s_status_vals = suggest("status = \"In", 12, &schema);
    assert_eq!(s_status_vals.len(), 1);
    assert_eq!(s_status_vals[0].insert_text, "In Progress");

    let s_in_vals = suggest("status IN (\"To Do\", ", 20, &schema);
    assert!(s_in_vals.iter().any(|s| s.label == "Done"));

    let s_assignee = suggest("assignee = ", 11, &schema);
    assert!(
        s_assignee
            .iter()
            .any(|s| s.label == "currentUser()" && s.kind == SuggestionKind::Function)
    );
    assert!(s_assignee.iter().any(|s| s.label == "membersOf(\"developers\")"));

    let s_sprint = suggest("sprint IN (", 11, &schema);
    assert!(s_sprint.iter().any(|s| s.label == "openSprints()"));

    let s_date = suggest("created >= ", 11, &schema);
    assert!(s_date.iter().any(|s| s.label == "startOfDay()"));
    assert!(s_date.iter().any(|s| s.label == "-7d"));

    // 4. Combinators & ORDER BY
    let s_after_clause = suggest("status = \"Done\" ", 16, &schema);
    assert!(s_after_clause.iter().any(|s| s.label == "AND"));
    assert!(s_after_clause.iter().any(|s| s.label == "ORDER BY"));

    let s_order = suggest("status = \"Done\" ORDER ", 22, &schema);
    assert_eq!(s_order[0].label, "BY");

    let s_order_fields = suggest("ORDER BY ", 9, &schema);
    assert!(s_order_fields.iter().any(|s| s.label == "created"));
    assert!(s_order_fields.iter().any(|s| s.label == "cf[123] (Customer Tier)"));

    let s_order_dir = suggest("ORDER BY created ", 17, &schema);
    assert!(s_order_dir.iter().any(|s| s.label == "ASC"));
    assert!(s_order_dir.iter().any(|s| s.label == "DESC"));

    // 5. UTF-8 boundary safe cursor
    let utf8_q = "summary ~ \"Tiếng Việt\" AND ";
    let s_utf8 = suggest(utf8_q, 14, &schema);
    assert!(!s_utf8.is_empty() || s_utf8.is_empty()); // must not panic
}

#[test]
fn compiler_supports_estimates_hierarchy_watchers_and_status_category() {
    let ctx = sample_ctx();
    let compiled = compile(
        "statusCategory = \"In Progress\" AND watcher = currentUser() AND epic = ORION-1 AND parent = ORION-2 AND originalEstimate >= 2h AND team = team-backend AND key = orion-5",
        &ctx,
    )
    .unwrap();

    assert!(compiled.where_sql.contains("s.category"));
    assert!(compiled.where_sql.contains("FROM issue_watchers iw"));
    assert!(compiled.where_sql.contains("i.epic_id"));
    assert!(compiled.where_sql.contains("i.parent_id"));
    assert!(compiled.where_sql.contains("i.original_estimate_minutes >= $"));
    assert!(compiled.where_sql.contains("i.team_id = $"));
    assert!(compiled.where_sql.contains("UPPER(i.key) = $"));
    assert!(compiled.params.contains(&CqlParam::I64(120)));
    assert!(compiled.params.contains(&CqlParam::Str("ORION-5".into())));
}

#[test]
fn compiler_expands_day_bounds_for_cf_date_and_datetime() {
    let ctx = sample_ctx();

    let c_lte = compile("cf[125] <= \"2026-12-10\"", &ctx).unwrap();
    assert!(c_lte.where_sql.contains("cfv.value_date < $"));
    assert!(
        c_lte
            .params
            .contains(&CqlParam::Timestamp("2026-12-11T00:00:00Z".parse().unwrap()))
    );

    let c_eq = compile("cf[125] = \"2026-12-10\"", &ctx).unwrap();
    assert!(c_eq.where_sql.contains("cfv.value_date >= $"));
    assert!(c_eq.where_sql.contains("cfv.value_date < $"));
    assert!(
        c_eq.params
            .contains(&CqlParam::Timestamp("2026-12-10T00:00:00Z".parse().unwrap()))
    );
    assert!(
        c_eq.params
            .contains(&CqlParam::Timestamp("2026-12-11T00:00:00Z".parse().unwrap()))
    );

    let c_gt = compile("cf[125] > \"2026-12-10\"", &ctx).unwrap();
    assert!(c_gt.where_sql.contains("cfv.value_date >= $"));
    assert!(
        c_gt.params
            .contains(&CqlParam::Timestamp("2026-12-11T00:00:00Z".parse().unwrap()))
    );
}

#[test]
fn compiler_was_empty_and_from_empty_exclude_created_baseline_old_value() {
    let ctx = sample_ctx();

    let c_was_empty = compile("status WAS EMPTY", &ctx).unwrap();
    assert!(c_was_empty.where_sql.contains("a.action <> 'created'"));
    assert!(c_was_empty.where_sql.contains("a.new_value IS NULL"));

    let c_from_empty = compile("assignee CHANGED FROM EMPTY", &ctx).unwrap();
    assert!(c_from_empty.where_sql.contains("a.action <> 'created'"));
    assert!(c_from_empty.where_sql.contains("a.old_value IS NULL"));
}

#[test]
fn parser_rejects_excessive_nesting_depth() {
    let deep_parens = format!("{}status = \"Done\"{}", "(".repeat(200), ")".repeat(200));
    let err = parse_cql(&deep_parens).unwrap_err();
    assert!(matches!(err, CqlError::Syntax { .. }));

    let deep_nots = format!("{}status = \"Done\"", "NOT ".repeat(200));
    let err_not = parse_cql(&deep_nots).unwrap_err();
    assert!(matches!(err_not, CqlError::Syntax { .. }));

    let ok_parens = format!("{}status = \"Done\"{}", "(".repeat(32), ")".repeat(32));
    assert!(parse_cql(&ok_parens).is_ok());
}
