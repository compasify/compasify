use serde::{Deserialize, Serialize};

use crate::compiler::CustomFieldType;
use crate::lexer::Keyword;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Project,
    Status,
    Priority,
    IssueType,
    Resolution,
    User,
    Team,
    Sprint,
    Text,
    Key,
    Number,
    Date,
    MultiValue,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutocompleteField {
    pub name: String,
    pub label: String,
    pub kind: FieldKind,
    pub sortable: bool,
    pub history_supported: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutocompleteCustomField {
    pub id: u64,
    pub name: String,
    pub field_key: String,
    pub field_type: CustomFieldType,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutocompleteSchema {
    pub fields: Vec<AutocompleteField>,
    pub projects: Vec<String>,
    pub statuses: Vec<String>,
    pub priorities: Vec<String>,
    pub issue_types: Vec<String>,
    pub resolutions: Vec<String>,
    pub users: Vec<String>,
    pub teams: Vec<String>,
    pub labels: Vec<String>,
    pub components: Vec<String>,
    pub versions: Vec<String>,
    pub sprints: Vec<String>,
    pub groups: Vec<String>,
    pub custom_fields: Vec<AutocompleteCustomField>,
}

impl Default for AutocompleteSchema {
    fn default() -> Self {
        Self {
            fields: standard_fields(),
            projects: Vec::new(),
            statuses: Vec::new(),
            priorities: Vec::new(),
            issue_types: Vec::new(),
            resolutions: Vec::new(),
            users: Vec::new(),
            teams: Vec::new(),
            labels: Vec::new(),
            components: Vec::new(),
            versions: Vec::new(),
            sprints: Vec::new(),
            groups: Vec::new(),
            custom_fields: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionKind {
    Field,
    Operator,
    Value,
    Function,
    Keyword,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    pub label: String,
    pub insert_text: String,
    pub kind: SuggestionKind,
    pub detail: Option<String>,
}

pub fn standard_fields() -> Vec<AutocompleteField> {
    vec![
        field("project", "Project", FieldKind::Project, true, false),
        field("status", "Status", FieldKind::Status, true, true),
        field("priority", "Priority", FieldKind::Priority, true, true),
        field("issuetype", "Issue Type", FieldKind::IssueType, true, true),
        field("resolution", "Resolution", FieldKind::Resolution, true, true),
        field("assignee", "Assignee", FieldKind::User, true, true),
        field("reporter", "Reporter", FieldKind::User, true, false),
        field("watcher", "Watchers", FieldKind::User, false, false),
        field("team", "Team", FieldKind::Team, true, false),
        field("sprint", "Sprint", FieldKind::Sprint, true, true),
        field("epic", "Epic Link", FieldKind::Key, true, true),
        field("parent", "Parent", FieldKind::Key, true, false),
        field("key", "Issue Key", FieldKind::Key, true, false),
        field("summary", "Summary", FieldKind::Text, true, true),
        field("description", "Description", FieldKind::Text, false, false),
        field("text", "Text (Full Search)", FieldKind::Text, false, false),
        field("labels", "Labels", FieldKind::MultiValue, false, false),
        field("component", "Component", FieldKind::MultiValue, false, false),
        field("fixVersion", "Fix Version", FieldKind::MultiValue, false, false),
        field(
            "affectedVersion",
            "Affects Version",
            FieldKind::MultiValue,
            false,
            false,
        ),
        field("created", "Created", FieldKind::Date, true, false),
        field("updated", "Updated", FieldKind::Date, true, false),
        field("duedate", "Due Date", FieldKind::Date, true, false),
        field("resolved", "Resolved", FieldKind::Date, true, false),
        field("storyPoints", "Story Points", FieldKind::Number, true, true),
        field("originalEstimate", "Original Estimate", FieldKind::Number, true, false),
        field(
            "remainingEstimate",
            "Remaining Estimate",
            FieldKind::Number,
            true,
            false,
        ),
        field("timeSpent", "Time Spent", FieldKind::Number, true, false),
    ]
}

fn field(name: &str, label: &str, kind: FieldKind, sortable: bool, history_supported: bool) -> AutocompleteField {
    AutocompleteField {
        name: name.into(),
        label: label.into(),
        kind,
        sortable,
        history_supported,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ScanTok {
    Word(String),
    Quoted(String),
    Op(String),
    LParen,
    RParen,
    Comma,
}

impl ScanTok {
    fn as_keyword(&self) -> Option<Keyword> {
        match self {
            ScanTok::Word(w) => Keyword::from_ident(w),
            _ => None,
        }
    }

    fn as_field_name(&self) -> Option<&str> {
        match self {
            ScanTok::Word(w) if Keyword::from_ident(w).is_none() => Some(w.as_str()),
            ScanTok::Quoted(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

/// Produce context-aware JQL autocomplete suggestions for `input` at byte offset `cursor`.
pub fn suggest(input: &str, cursor: usize, dict: &AutocompleteSchema) -> Vec<Suggestion> {
    let mut end = cursor.min(input.len());
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    let prefix = &input[..end];
    let (tokens, partial, inside_quotes) = scan_prefix(prefix);

    // Check ORDER BY context first by scanning backwards for `ORDER`
    if let Some(order_idx) = tokens.iter().rposition(|t| t.as_keyword() == Some(Keyword::Order)) {
        let after_order = &tokens[order_idx + 1..];
        return suggest_order_by(after_order, &partial, dict);
    }

    if tokens.is_empty() {
        return filter_suggestions(suggest_fields_and_not(dict, true), &partial);
    }

    let last = tokens.last().unwrap();

    // After `ORDER` -> `BY` (already handled above if `ORDER` present, so `after_order` is empty)
    // After `(`, `AND`, `OR`, `NOT` (when `NOT` is not `IS NOT`, `NOT IN`, `WAS NOT`)
    if matches!(last, ScanTok::LParen) {
        // Could be `IN (` or `DURING (` or grouping `(`
        if let Some(ctx) = find_enclosing_list_context(&tokens, dict, inside_quotes) {
            return filter_suggestions(ctx, &partial);
        }
        return filter_suggestions(suggest_fields_and_not(dict, true), &partial);
    }

    if matches!(last, ScanTok::Comma) {
        if let Some(ctx) = find_enclosing_list_context(&tokens, dict, inside_quotes) {
            return filter_suggestions(ctx, &partial);
        }
        return Vec::new();
    }

    if last.as_keyword() == Some(Keyword::And) || last.as_keyword() == Some(Keyword::Or) {
        return filter_suggestions(suggest_fields_and_not(dict, true), &partial);
    }

    if last.as_keyword() == Some(Keyword::Not) {
        let prev = tokens.get(tokens.len().saturating_sub(2));
        if prev.and_then(ScanTok::as_keyword) == Some(Keyword::Is) {
            return filter_suggestions(
                vec![
                    kw_suggestion("EMPTY", "Field has no value"),
                    kw_suggestion("NULL", "Field is null"),
                ],
                &partial,
            );
        }
        if prev.and_then(ScanTok::as_keyword) == Some(Keyword::Was) {
            let field_name = find_current_clause_field(&tokens).unwrap_or_default();
            return filter_suggestions(suggest_values_for_field(&field_name, dict, inside_quotes), &partial);
        }
        // `field NOT` -> `IN`
        if prev.and_then(ScanTok::as_field_name).is_some() {
            return filter_suggestions(vec![kw_suggestion("IN", "Matches any value in list")], &partial);
        }
        return filter_suggestions(suggest_fields_and_not(dict, false), &partial);
    }

    if last.as_keyword() == Some(Keyword::Is) {
        return filter_suggestions(
            vec![
                kw_suggestion("EMPTY", "Field has no value"),
                kw_suggestion("NOT", "Negate empty check"),
                kw_suggestion("NULL", "Field is null"),
            ],
            &partial,
        );
    }

    if matches!(
        last.as_keyword(),
        Some(Keyword::In | Keyword::Was | Keyword::From | Keyword::To)
    ) {
        let field_name = find_current_clause_field(&tokens).unwrap_or_default();
        return filter_suggestions(suggest_values_for_field(&field_name, dict, inside_quotes), &partial);
    }

    if last.as_keyword() == Some(Keyword::By) {
        return filter_suggestions(suggest_user_values(dict, inside_quotes), &partial);
    }

    if matches!(last.as_keyword(), Some(Keyword::On | Keyword::Before | Keyword::After)) {
        return filter_suggestions(suggest_date_values(), &partial);
    }

    if matches!(last, ScanTok::Op(_)) {
        let field_name = find_current_clause_field(&tokens).unwrap_or_default();
        return filter_suggestions(suggest_values_for_field(&field_name, dict, inside_quotes), &partial);
    }

    // If `last` is a field name at the start of a clause (after start / `(` / `AND` / `OR` / `NOT`)
    if is_at_operator_position(&tokens)
        && let Some(field_name) = last.as_field_name()
    {
        return filter_suggestions(suggest_operators_for_field(field_name, dict), &partial);
    }

    if is_in_history_clause(&tokens) {
        let out = vec![
            kw_suggestion("FROM", "Previous value"),
            kw_suggestion("TO", "New value"),
            kw_suggestion("BY", "Actor who made the change"),
            kw_suggestion("ON", "On specific date"),
            kw_suggestion("BEFORE", "Before date/time"),
            kw_suggestion("AFTER", "After date/time"),
            kw_suggestion("DURING", "Within date range"),
            kw_suggestion("AND", "Logical AND"),
            kw_suggestion("OR", "Logical OR"),
            kw_suggestion("ORDER BY", "Sort results"),
        ];
        return filter_suggestions(out, &partial);
    }

    // Default: after a completed clause value or `)`
    filter_suggestions(
        vec![
            kw_suggestion("AND", "Combine conditions with AND"),
            kw_suggestion("OR", "Combine conditions with OR"),
            kw_suggestion("ORDER BY", "Sort matching issues"),
        ],
        &partial,
    )
}

fn suggest_order_by(after_order: &[ScanTok], partial: &str, dict: &AutocompleteSchema) -> Vec<Suggestion> {
    if after_order.is_empty() {
        return filter_suggestions(vec![kw_suggestion("BY", "Sort clause")], partial);
    }
    let last = after_order.last().unwrap();
    if last.as_keyword() == Some(Keyword::By) || matches!(last, ScanTok::Comma) {
        return filter_suggestions(suggest_sortable_fields(dict), partial);
    }
    if last.as_keyword() == Some(Keyword::Asc) || last.as_keyword() == Some(Keyword::Desc) {
        return filter_suggestions(
            vec![Suggestion {
                label: ",".into(),
                insert_text: ", ".into(),
                kind: SuggestionKind::Keyword,
                detail: Some("Add another sort field".into()),
            }],
            partial,
        );
    }
    // After a sort field name
    filter_suggestions(
        vec![
            kw_suggestion("ASC", "Sort ascending"),
            kw_suggestion("DESC", "Sort descending"),
        ],
        partial,
    )
}

fn suggest_fields_and_not(dict: &AutocompleteSchema, include_not: bool) -> Vec<Suggestion> {
    let mut out: Vec<Suggestion> = dict
        .fields
        .iter()
        .map(|f| Suggestion {
            label: f.name.clone(),
            insert_text: f.name.clone(),
            kind: SuggestionKind::Field,
            detail: Some(f.label.clone()),
        })
        .collect();

    for cf in &dict.custom_fields {
        let cf_ref = format!("cf[{}]", cf.id);
        out.push(Suggestion {
            label: format!("{} ({cf_ref})", cf.name),
            insert_text: if cf.name.contains(' ') {
                format!("\"{}\"", cf.name)
            } else {
                cf.name.clone()
            },
            kind: SuggestionKind::Field,
            detail: Some(format!("Custom field ({cf_ref})")),
        });
    }

    if include_not {
        out.push(kw_suggestion("NOT", "Negate expression"));
    }
    out
}

fn suggest_sortable_fields(dict: &AutocompleteSchema) -> Vec<Suggestion> {
    let mut out: Vec<Suggestion> = dict
        .fields
        .iter()
        .filter(|f| f.sortable)
        .map(|f| Suggestion {
            label: f.name.clone(),
            insert_text: f.name.clone(),
            kind: SuggestionKind::Field,
            detail: Some(f.label.clone()),
        })
        .collect();
    for cf in &dict.custom_fields {
        out.push(Suggestion {
            label: format!("cf[{}] ({})", cf.id, cf.name),
            insert_text: format!("cf[{}]", cf.id),
            kind: SuggestionKind::Field,
            detail: Some("Custom field".into()),
        });
    }
    out
}

fn suggest_operators_for_field(field_name: &str, dict: &AutocompleteSchema) -> Vec<Suggestion> {
    let kind = resolve_field_kind(field_name, dict);
    let mut ops = Vec::new();
    match kind {
        FieldKind::Text => {
            ops.push(op_suggestion("~", "Contains text"));
            ops.push(op_suggestion("!~", "Does not contain text"));
            ops.push(op_suggestion("=", "Exact match"));
            ops.push(op_suggestion("!=", "Not equal"));
            ops.push(op_suggestion("IS EMPTY", "Field is empty"));
            ops.push(op_suggestion("IS NOT EMPTY", "Field is not empty"));
        }
        FieldKind::Date => {
            ops.push(op_suggestion(">=", "On or after"));
            ops.push(op_suggestion("<=", "On or before"));
            ops.push(op_suggestion(">", "After"));
            ops.push(op_suggestion("<", "Before"));
            ops.push(op_suggestion("=", "Equals"));
            ops.push(op_suggestion("!=", "Not equal"));
            ops.push(op_suggestion("IS EMPTY", "Field is empty"));
            ops.push(op_suggestion("IS NOT EMPTY", "Field is not empty"));
        }
        FieldKind::Number => {
            ops.push(op_suggestion("=", "Equals"));
            ops.push(op_suggestion("!=", "Not equal"));
            ops.push(op_suggestion(">", "Greater than"));
            ops.push(op_suggestion(">=", "Greater than or equal"));
            ops.push(op_suggestion("<", "Less than"));
            ops.push(op_suggestion("<=", "Less than or equal"));
            ops.push(op_suggestion("IN", "In list"));
            ops.push(op_suggestion("NOT IN", "Not in list"));
            ops.push(op_suggestion("IS EMPTY", "Field is empty"));
            ops.push(op_suggestion("IS NOT EMPTY", "Field is not empty"));
        }
        FieldKind::Key => {
            ops.push(op_suggestion("=", "Equals"));
            ops.push(op_suggestion("!=", "Not equal"));
            ops.push(op_suggestion("IN", "In list"));
            ops.push(op_suggestion("NOT IN", "Not in list"));
            ops.push(op_suggestion("~", "Contains"));
            ops.push(op_suggestion("!~", "Does not contain"));
        }
        FieldKind::MultiValue => {
            ops.push(op_suggestion("=", "Contains value"));
            ops.push(op_suggestion("!=", "Does not contain value"));
            ops.push(op_suggestion("IN", "Matches any in list"));
            ops.push(op_suggestion("NOT IN", "Matches none in list"));
            ops.push(op_suggestion("IS EMPTY", "Has no values"));
            ops.push(op_suggestion("IS NOT EMPTY", "Has at least one value"));
        }
        FieldKind::Custom => {
            ops.push(op_suggestion("=", "Equals"));
            ops.push(op_suggestion("!=", "Not equal"));
            ops.push(op_suggestion("~", "Contains"));
            ops.push(op_suggestion("!~", "Does not contain"));
            ops.push(op_suggestion(">", "Greater than"));
            ops.push(op_suggestion(">=", "Greater than or equal"));
            ops.push(op_suggestion("<", "Less than"));
            ops.push(op_suggestion("<=", "Less than or equal"));
            ops.push(op_suggestion("IN", "In list"));
            ops.push(op_suggestion("NOT IN", "Not in list"));
            ops.push(op_suggestion("IS EMPTY", "Field is empty"));
            ops.push(op_suggestion("IS NOT EMPTY", "Field is not empty"));
        }
        FieldKind::Project
        | FieldKind::Status
        | FieldKind::Priority
        | FieldKind::IssueType
        | FieldKind::Resolution
        | FieldKind::User
        | FieldKind::Team
        | FieldKind::Sprint => {
            ops.push(op_suggestion("=", "Equals"));
            ops.push(op_suggestion("!=", "Not equal"));
            ops.push(op_suggestion("IN", "Matches any in list"));
            ops.push(op_suggestion("NOT IN", "Matches none in list"));
            ops.push(op_suggestion("IS EMPTY", "Field is empty"));
            ops.push(op_suggestion("IS NOT EMPTY", "Field is not empty"));
            if matches!(
                kind,
                FieldKind::Status
                    | FieldKind::Priority
                    | FieldKind::IssueType
                    | FieldKind::Resolution
                    | FieldKind::User
                    | FieldKind::Sprint
                    | FieldKind::Custom
            ) {
                ops.push(op_suggestion("WAS", "Previously had value"));
                ops.push(op_suggestion("WAS NOT", "Never had value"));
                ops.push(op_suggestion("CHANGED", "Value changed"));
            }
        }
    }
    ops
}

fn suggest_values_for_field(field_name: &str, dict: &AutocompleteSchema, inside_quotes: bool) -> Vec<Suggestion> {
    let kind = resolve_field_kind(field_name, dict);
    match kind {
        FieldKind::Project => list_values(&dict.projects, "Project", inside_quotes),
        FieldKind::Status => list_values(&dict.statuses, "Status", inside_quotes),
        FieldKind::Priority => list_values(&dict.priorities, "Priority", inside_quotes),
        FieldKind::IssueType => list_values(&dict.issue_types, "Issue Type", inside_quotes),
        FieldKind::Resolution => {
            let mut out = list_values(&dict.resolutions, "Resolution", inside_quotes);
            out.push(val_suggestion("Unresolved", "Unresolved", "No resolution"));
            out
        }
        FieldKind::User => suggest_user_values(dict, inside_quotes),
        FieldKind::Team => list_values(&dict.teams, "Team", inside_quotes),
        FieldKind::Sprint => {
            let mut out = vec![
                fn_suggestion("@current", "Active cycle / current sprint"),
                fn_suggestion("@next", "Next upcoming cycle / sprint"),
                fn_suggestion("@previous", "Most recently closed cycle / sprint"),
                fn_suggestion("openSprints()", "Currently active sprints"),
                fn_suggestion("futureSprints()", "Planned future sprints"),
                fn_suggestion("closedSprints()", "Completed sprints"),
            ];
            out.extend(list_values(&dict.sprints, "Sprint", inside_quotes));
            out
        }
        FieldKind::Date => suggest_date_values(),
        FieldKind::MultiValue => {
            let lower = field_name.to_ascii_lowercase();
            if lower.starts_with("label") {
                list_values(&dict.labels, "Label", inside_quotes)
            } else if lower.starts_with("component") {
                list_values(&dict.components, "Component", inside_quotes)
            } else {
                list_values(&dict.versions, "Version", inside_quotes)
            }
        }
        FieldKind::Custom => {
            if let Some(cf) = find_custom_field(field_name, dict) {
                if matches!(
                    cf.field_type,
                    CustomFieldType::UserPicker | CustomFieldType::MultiUserPicker
                ) {
                    return suggest_user_values(dict, inside_quotes);
                }
                if matches!(cf.field_type, CustomFieldType::Date | CustomFieldType::Datetime) {
                    return suggest_date_values();
                }
                return list_values(&cf.options, &cf.name, inside_quotes);
            }
            Vec::new()
        }
        FieldKind::Key => vec![
            fn_suggestion("linkedIssues(\"KEY\")", "Issues linked to the given key"),
            fn_suggestion("childIssuesOf(\"KEY\")", "All descendants of the given issue key"),
        ],
        FieldKind::Text | FieldKind::Number => Vec::new(),
    }
}

fn suggest_user_values(dict: &AutocompleteSchema, inside_quotes: bool) -> Vec<Suggestion> {
    let mut out = Vec::new();
    if !inside_quotes {
        out.push(fn_suggestion("currentUser()", "Logged-in user"));
        for g in &dict.groups {
            out.push(fn_suggestion(
                &format!("membersOf(\"{g}\")"),
                &format!("Members of group {g}"),
            ));
        }
        if dict.groups.is_empty() {
            out.push(fn_suggestion("membersOf(\"\")", "Members of a user group"));
        }
        out.push(kw_suggestion("EMPTY", "Unassigned"));
    }
    out.extend(list_values(&dict.users, "User", inside_quotes));
    out
}

fn suggest_date_values() -> Vec<Suggestion> {
    vec![
        fn_suggestion("startOfDay()", "Start of today (UTC)"),
        fn_suggestion("endOfDay()", "End of today (UTC)"),
        fn_suggestion("startOfWeek()", "Start of current week"),
        fn_suggestion("endOfWeek()", "End of current week"),
        fn_suggestion("startOfMonth()", "Start of current month"),
        fn_suggestion("endOfMonth()", "End of current month"),
        fn_suggestion("now()", "Current timestamp"),
        val_suggestion("-1d", "-1d", "1 day ago"),
        val_suggestion("-7d", "-7d", "7 days ago"),
        val_suggestion("-30d", "-30d", "30 days ago"),
    ]
}

fn list_values(values: &[String], detail: &str, inside_quotes: bool) -> Vec<Suggestion> {
    values
        .iter()
        .map(|v| {
            let insert_text = if inside_quotes {
                v.clone()
            } else if v.contains(' ') {
                format!("\"{v}\"")
            } else {
                v.clone()
            };
            val_suggestion(v, &insert_text, detail)
        })
        .collect()
}

fn resolve_field_kind(field_name: &str, dict: &AutocompleteSchema) -> FieldKind {
    if let Some(f) = dict.fields.iter().find(|f| f.name.eq_ignore_ascii_case(field_name)) {
        return f.kind;
    }
    let lower = field_name.to_ascii_lowercase();
    match lower.as_str() {
        "type" | "issue_type" | "issue type" => FieldKind::IssueType,
        "issuekey" => FieldKind::Key,
        "storypoints" | "story_points" | "story points" => FieldKind::Number,
        "due" | "createddate" | "updateddate" | "resolutiondate" | "startdate" => FieldKind::Date,
        "label" | "components" | "fixversions" | "affectedversions" | "affectsversion" | "versions" => {
            FieldKind::MultiValue
        }
        "watchers" | "voter" | "voters" => FieldKind::User,
        _ => {
            if find_custom_field(field_name, dict).is_some() || lower.starts_with("cf[") {
                FieldKind::Custom
            } else {
                FieldKind::Text
            }
        }
    }
}

fn find_custom_field<'a>(field_name: &str, dict: &'a AutocompleteSchema) -> Option<&'a AutocompleteCustomField> {
    if let Some(inner) = field_name
        .strip_prefix("cf[")
        .or_else(|| field_name.strip_prefix("CF["))
        .and_then(|s| s.strip_suffix(']'))
        && let Ok(id) = inner.trim().parse::<u64>()
    {
        return dict.custom_fields.iter().find(|cf| cf.id == id);
    }
    dict.custom_fields
        .iter()
        .find(|cf| cf.name.eq_ignore_ascii_case(field_name) || cf.field_key.eq_ignore_ascii_case(field_name))
}

fn find_current_clause_field(tokens: &[ScanTok]) -> Option<String> {
    for i in (0..tokens.len()).rev() {
        let kw = tokens[i].as_keyword();
        if matches!(kw, Some(Keyword::And | Keyword::Or | Keyword::Order)) || matches!(tokens[i], ScanTok::LParen) {
            return tokens
                .get(i + 1)
                .and_then(ScanTok::as_field_name)
                .map(ToString::to_string);
        }
    }
    tokens.first().and_then(ScanTok::as_field_name).map(ToString::to_string)
}

fn is_at_operator_position(tokens: &[ScanTok]) -> bool {
    let n = tokens.len();
    if n == 1 {
        return tokens[0].as_field_name().is_some();
    }
    let prev = &tokens[n - 2];
    matches!(prev, ScanTok::LParen) || matches!(prev.as_keyword(), Some(Keyword::And | Keyword::Or | Keyword::Not))
}

fn is_in_history_clause(tokens: &[ScanTok]) -> bool {
    for tok in tokens.iter().rev() {
        match tok.as_keyword() {
            Some(Keyword::Was | Keyword::Changed) => return true,
            Some(Keyword::And | Keyword::Or | Keyword::Order) => return false,
            _ if matches!(tok, ScanTok::LParen) => return false,
            _ => {}
        }
    }
    false
}

fn find_enclosing_list_context(
    tokens: &[ScanTok],
    dict: &AutocompleteSchema,
    inside_quotes: bool,
) -> Option<Vec<Suggestion>> {
    // Walk backward to find unmatched '('
    let mut depth = 0i32;
    for i in (0..tokens.len()).rev() {
        match &tokens[i] {
            ScanTok::RParen => depth += 1,
            ScanTok::LParen => {
                if depth == 0 {
                    if i >= 1 && tokens[i - 1].as_keyword() == Some(Keyword::During) {
                        return Some(suggest_date_values());
                    }
                    if i >= 1 && tokens[i - 1].as_keyword() == Some(Keyword::In) {
                        let field_name = find_current_clause_field(&tokens[..i])?;
                        return Some(suggest_values_for_field(&field_name, dict, inside_quotes));
                    }
                    return None;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

fn scan_prefix(prefix: &str) -> (Vec<ScanTok>, String, bool) {
    let mut tokens = Vec::new();
    let chars: Vec<(usize, char)> = prefix.char_indices().collect();
    let mut i = 0;

    while i < chars.len() {
        let (byte_idx, ch) = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        match ch {
            '(' => {
                tokens.push(ScanTok::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(ScanTok::RParen);
                i += 1;
            }
            ',' => {
                tokens.push(ScanTok::Comma);
                i += 1;
            }
            '=' => {
                tokens.push(ScanTok::Op("=".into()));
                i += 1;
            }
            '~' => {
                tokens.push(ScanTok::Op("~".into()));
                i += 1;
            }
            '!' => {
                if i + 1 < chars.len() && matches!(chars[i + 1].1, '=' | '~') {
                    tokens.push(ScanTok::Op(format!("!{}", chars[i + 1].1)));
                    i += 2;
                } else {
                    return (tokens, prefix[byte_idx..].to_string(), false);
                }
            }
            '>' | '<' => {
                if i + 1 < chars.len() && chars[i + 1].1 == '=' {
                    tokens.push(ScanTok::Op(format!("{ch}=")));
                    i += 2;
                } else {
                    tokens.push(ScanTok::Op(ch.to_string()));
                    i += 1;
                }
            }
            '"' | '\'' => {
                let quote = ch;
                i += 1;
                let mut val = String::new();
                let mut closed = false;
                while i < chars.len() {
                    let c = chars[i].1;
                    if c == '\\' && i + 1 < chars.len() {
                        val.push(chars[i + 1].1);
                        i += 2;
                        continue;
                    }
                    if c == quote {
                        closed = true;
                        i += 1;
                        break;
                    }
                    val.push(c);
                    i += 1;
                }
                if !closed {
                    return (tokens, val, true);
                }
                tokens.push(ScanTok::Quoted(val));
            }
            _ => {
                let start = byte_idx;
                let mut end = byte_idx + ch.len_utf8();
                i += 1;
                while i < chars.len() {
                    let (b, c) = chars[i];
                    if c.is_whitespace() || matches!(c, '(' | ')' | ',' | '=' | '~' | '!' | '>' | '<' | '"' | '\'') {
                        break;
                    }
                    end = b + c.len_utf8();
                    i += 1;
                }
                let word = &prefix[start..end];
                if i == chars.len() {
                    // Word touches the cursor without trailing whitespace/operator
                    return (tokens, word.to_string(), false);
                }
                tokens.push(ScanTok::Word(word.to_string()));
            }
        }
    }

    (tokens, String::new(), false)
}

fn filter_suggestions(items: Vec<Suggestion>, partial: &str) -> Vec<Suggestion> {
    if partial.is_empty() {
        return items;
    }
    let p_lower = partial.to_ascii_lowercase();
    items
        .into_iter()
        .filter(|s| {
            s.label.to_ascii_lowercase().contains(&p_lower) || s.insert_text.to_ascii_lowercase().contains(&p_lower)
        })
        .collect()
}

fn kw_suggestion(kw: &str, detail: &str) -> Suggestion {
    Suggestion {
        label: kw.into(),
        insert_text: kw.into(),
        kind: SuggestionKind::Keyword,
        detail: Some(detail.into()),
    }
}

fn op_suggestion(op: &str, detail: &str) -> Suggestion {
    Suggestion {
        label: op.into(),
        insert_text: op.into(),
        kind: SuggestionKind::Operator,
        detail: Some(detail.into()),
    }
}

fn fn_suggestion(call: &str, detail: &str) -> Suggestion {
    Suggestion {
        label: call.into(),
        insert_text: call.into(),
        kind: SuggestionKind::Function,
        detail: Some(detail.into()),
    }
}

fn val_suggestion(label: &str, insert_text: &str, detail: &str) -> Suggestion {
    Suggestion {
        label: label.into(),
        insert_text: insert_text.into(),
        kind: SuggestionKind::Value,
        detail: Some(detail.into()),
    }
}
