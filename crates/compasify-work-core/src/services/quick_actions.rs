use laravel::time::{ToSpan, civil::Date};
use serde::Serialize;

/// A single slash command parsed from the Command Window (`Ctrl+Alt+J`) or
/// Markdown Quick Actions in issue comments.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum QuickActionCommand {
    Assign { target: String },
    Unassign,
    Status { name: String },
    Priority { name: String },
    Spend { minutes: i32, raw: String },
    Due { date: Option<Date> },
    Label { name: String },
    Unlabel { name: String },
    Points { value: Option<f64> },
    Hold { reason: Option<String> },
    Unhold,
    Silent,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ParsedQuickActions {
    pub commands: Vec<QuickActionCommand>,
    pub remaining_body: String,
    pub silent: bool,
}

/// Parses slash-command lines (e.g. `/assign @alice`, `/status In Progress`,
/// `/spend 1h 30m`, `/due +3d`, `/label env::prod`, `/priority High`, `/silent`)
/// from free-form text or a Command Window input, returning the parsed
/// commands and the remaining non-command text.
pub fn parse_quick_actions(input: &str, today: Date) -> ParsedQuickActions {
    let mut commands = Vec::new();
    let mut kept_lines = Vec::new();
    let mut silent = false;

    for raw_line in input.lines() {
        let trimmed = raw_line.trim();
        if let Some(cmd) = parse_single_line(trimmed, today) {
            if matches!(cmd, QuickActionCommand::Silent) {
                silent = true;
            }
            commands.push(cmd);
        } else {
            kept_lines.push(raw_line);
        }
    }

    ParsedQuickActions {
        commands,
        remaining_body: kept_lines.join("\n").trim().to_owned(),
        silent,
    }
}

fn parse_single_line(line: &str, today: Date) -> Option<QuickActionCommand> {
    let rest = line.strip_prefix('/')?;
    let mut parts = rest.splitn(2, char::is_whitespace);
    let verb = parts.next()?.trim().to_ascii_lowercase();
    let arg = parts.next().map(str::trim).unwrap_or("");

    match verb.as_str() {
        "silent" | "quiet" => Some(QuickActionCommand::Silent),
        "unassign" => Some(QuickActionCommand::Unassign),
        "assign" => {
            if arg.is_empty() || arg.eq_ignore_ascii_case("none") || arg.eq_ignore_ascii_case("unassigned") {
                Some(QuickActionCommand::Unassign)
            } else {
                Some(QuickActionCommand::Assign {
                    target: arg.trim_start_matches('@').to_owned(),
                })
            }
        }
        "status" | "state" if !arg.is_empty() => Some(QuickActionCommand::Status {
            name: arg.trim_matches('"').to_owned(),
        }),
        "priority" | "prio" if !arg.is_empty() => Some(QuickActionCommand::Priority {
            name: arg.trim_matches('"').to_owned(),
        }),
        "spend" | "log" if !arg.is_empty() => {
            let minutes = parse_duration_minutes(arg)?;
            Some(QuickActionCommand::Spend {
                minutes,
                raw: arg.to_owned(),
            })
        }
        "due" => {
            if arg.is_empty() || arg.eq_ignore_ascii_case("none") || arg.eq_ignore_ascii_case("clear") {
                Some(QuickActionCommand::Due { date: None })
            } else {
                parse_due_date(arg, today).map(|d| QuickActionCommand::Due { date: Some(d) })
            }
        }
        "label" | "tag" if !arg.is_empty() => Some(QuickActionCommand::Label {
            name: arg.trim_matches('"').to_owned(),
        }),
        "unlabel" | "untag" if !arg.is_empty() => Some(QuickActionCommand::Unlabel {
            name: arg.trim_matches('"').to_owned(),
        }),
        "points" | "estimate" => {
            if arg.is_empty() || arg.eq_ignore_ascii_case("none") {
                Some(QuickActionCommand::Points { value: None })
            } else {
                arg.parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .map(|v| QuickActionCommand::Points { value: Some(v) })
            }
        }
        "hold" | "on_hold" => Some(QuickActionCommand::Hold {
            reason: (!arg.is_empty()).then(|| arg.to_owned()),
        }),
        "unhold" | "resume" => Some(QuickActionCommand::Unhold),
        _ => None,
    }
}

pub fn parse_duration_minutes(raw: &str) -> Option<i32> {
    let mut total = 0_i32;
    let mut matched = false;
    for token in raw.split_whitespace() {
        let t = token.trim().to_ascii_lowercase();
        let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            return None;
        }
        let qty: i32 = digits.parse().ok()?;
        let unit = &t[digits.len()..];
        let mult = match unit {
            "m" | "min" | "mins" | "" => 1,
            "h" | "hr" | "hrs" => 60,
            "d" | "day" | "days" => 8 * 60,
            "w" | "wk" | "wks" => 5 * 8 * 60,
            _ => return None,
        };
        total = total.saturating_add(qty.saturating_mul(mult));
        matched = true;
    }
    (matched && total > 0).then_some(total)
}

fn parse_due_date(raw: &str, today: Date) -> Option<Date> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed == "today" {
        return Some(today);
    }
    if trimmed == "tomorrow" {
        return today.checked_add(1.days()).ok();
    }
    if let Some(rest) = trimmed.strip_prefix('+') {
        if let Some(days) = rest.strip_suffix('d').and_then(|n| n.parse::<i64>().ok()) {
            return today.checked_add(days.days()).ok();
        }
        if let Some(weeks) = rest.strip_suffix('w').and_then(|n| n.parse::<i64>().ok()) {
            return today.checked_add((weeks * 7).days()).ok();
        }
    }
    raw.trim().parse::<Date>().ok()
}

/// Normalizes a label list with Scoped Label mutual exclusion (`key::value`):
/// when multiple labels share the same `<scope>::` prefix (case-insensitive),
/// the LAST occurrence wins so adding `env::prod` replaces `env::staging`.
pub fn normalize_scoped_labels(labels: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in labels {
        let name = raw.trim();
        if name.is_empty() {
            continue;
        }
        if let Some((scope, _)) = name.split_once("::") {
            let scope_lower = scope.trim().to_ascii_lowercase();
            if !scope_lower.is_empty() {
                out.retain(|existing| {
                    existing
                        .split_once("::")
                        .map(|(s, _)| s.trim().to_ascii_lowercase() != scope_lower)
                        .unwrap_or(true)
                });
            }
        }
        if !out.iter().any(|e| e.eq_ignore_ascii_case(name)) {
            out.push(name.to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quick_actions_and_preserves_comment_text() {
        let today: Date = "2026-05-01".parse().unwrap();
        let parsed = parse_quick_actions(
            "Looks ready for QA.\n/assign @alice\n/status In Review\n/spend 1h 30m\n/due +5d\n/label env::staging\n/silent",
            today,
        );
        assert!(parsed.silent);
        assert_eq!(parsed.remaining_body, "Looks ready for QA.");
        assert_eq!(parsed.commands.len(), 6);
        assert!(matches!(
            &parsed.commands[2],
            QuickActionCommand::Spend { minutes: 90, .. }
        ));
        assert!(matches!(
            &parsed.commands[3],
            QuickActionCommand::Due { date: Some(d) } if *d == "2026-05-06".parse::<Date>().unwrap()
        ));
    }

    #[test]
    fn scoped_labels_enforce_mutual_exclusion() {
        let out = normalize_scoped_labels(vec![
            "backend".into(),
            "env::staging".into(),
            "priority::p2".into(),
            "env::prod".into(),
        ]);
        assert_eq!(out, vec!["backend", "priority::p2", "env::prod"]);
    }
}
