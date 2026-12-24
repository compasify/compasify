use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// Parsed Compasify Smart Commit directive extracted from a Git commit message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartCommitCommand {
    pub issue_key: String,
    pub time_minutes: Option<i32>,
    pub comment: Option<String>,
    pub transition_slug: Option<String>,
}

/// Extracts unique issue keys matching `[A-Z][A-Z0-9]{1,9}-\d+` in order of appearance.
///
/// A leading `#` marks a deliberate reference, so `#kan-12` is accepted in lowercase and returned as `KAN-12`.
pub fn extract_issue_keys(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut keys = Vec::new();
    let mut seen = HashSet::new();
    let mut i = 0;

    while i < len {
        let any_case = is_reference_mark(bytes, i);
        let in_prefix = |byte: u8| byte.is_ascii_uppercase() || (any_case && byte.is_ascii_lowercase());
        if !in_prefix(bytes[i]) {
            i += 1;
            continue;
        }
        if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }

        let start = i;
        let mut j = i + 1;
        while j < len && (in_prefix(bytes[j]) || bytes[j].is_ascii_digit()) {
            j += 1;
        }

        let prefix_len = j - start;
        if (2..=10).contains(&prefix_len) && j < len && bytes[j] == b'-' {
            let num_start = j + 1;
            let mut k = num_start;
            while k < len && bytes[k].is_ascii_digit() {
                k += 1;
            }
            if k > num_start && (k == len || !bytes[k].is_ascii_alphanumeric()) {
                let candidate = text[start..k].to_ascii_uppercase();
                if seen.insert(candidate.clone()) {
                    keys.push(candidate);
                }
                i = k;
                continue;
            }
        }

        i += 1;
    }

    keys
}

/// Whether the character before `index` is a `#` that starts a reference rather than a URL anchor or `group/repo#12`.
fn is_reference_mark(bytes: &[u8], index: usize) -> bool {
    index > 0
        && bytes[index - 1] == b'#'
        && (index == 1 || !(bytes[index - 2].is_ascii_alphanumeric() || matches!(bytes[index - 2], b'/' | b'_' | b'-')))
}

/// Extracts issue keys from a branch name, where lowercase keys such as `feat/kan-12` are the norm.
///
/// Prose stays case-sensitive because words like `utf-8` would otherwise read as keys.
pub fn extract_branch_issue_keys(branch: &str) -> Vec<String> {
    extract_issue_keys(&branch.to_ascii_uppercase())
}

const CLOSING_WORDS: [&str; 9] = [
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];
const REFERENCE_WORDS: [&str; 4] = ["ref", "refs", "references", "issueid"];

/// Byte offset just past the first whole word of `line` contained in `words`.
fn after_first_word(line: &str, words: &[&[&str]]) -> Option<usize> {
    let mut start = None;
    for (index, ch) in line.char_indices().chain([(line.len(), ' ')]) {
        if ch.is_alphanumeric() || ch == '_' {
            start.get_or_insert(index);
        } else if let Some(begin) = start.take() {
            let word = &line[begin..index];
            if words
                .iter()
                .any(|group| group.iter().any(|known| word.eq_ignore_ascii_case(known)))
            {
                return Some(index);
            }
        }
    }
    None
}

/// Issue keys a merge request delivers: those in its title or branch, or after a closing word in its description.
/// A key merely mentioned in the description is related work, not delivered work.
pub fn merge_request_delivered_keys(title: &str, source_branch: &str, description: Option<&str>) -> Vec<String> {
    let mut keys = extract_issue_keys(title);
    keys.extend(extract_branch_issue_keys(source_branch));
    for line in description.unwrap_or("").lines() {
        if let Some(offset) = after_first_word(line, &[&CLOSING_WORDS]) {
            keys.extend(extract_issue_keys(&line[offset..]));
        }
    }
    let mut seen = HashSet::new();
    keys.retain(|key| seen.insert(key.clone()));
    keys
}

/// Redmine-style numeric references (`#1234`, `refs #12, #13`) in order of appearance.
pub fn extract_numeric_references(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut numbers: Vec<String> = Vec::new();
    for (mark, _) in text.match_indices('#') {
        let start = mark + 1;
        if !is_reference_mark(bytes, start) {
            continue;
        }
        let rest = &text[start..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let ends_cleanly = !rest[digits..].starts_with(|ch: char| ch.is_alphanumeric());
        if (1..=18).contains(&digits) && ends_cleanly && !numbers.iter().any(|known| known == &rest[..digits]) {
            numbers.push(rest[..digits].to_owned());
        }
    }
    numbers
}

/// Redmine numbers a merge request delivers: after `refs` or a closing word in its title, or after a closing word in
/// its description. A bare `#10` may be ordinary prose, so it links an issue but never completes it.
pub fn merge_request_delivered_numbers(title: &str, description: Option<&str>) -> Vec<String> {
    let mut numbers = Vec::new();
    if let Some(offset) = after_first_word(title, &[&CLOSING_WORDS, &REFERENCE_WORDS]) {
        numbers.extend(extract_numeric_references(&title[offset..]));
    }
    for line in description.unwrap_or("").lines() {
        if let Some(offset) = after_first_word(line, &[&CLOSING_WORDS]) {
            numbers.extend(extract_numeric_references(&line[offset..]));
        }
    }
    let mut seen = HashSet::new();
    numbers.retain(|number| seen.insert(number.clone()));
    numbers
}

/// Parses Compasify Smart Commit commands from a commit message.
///
/// Supported syntax:
/// - `KEY-123 #time 1w 2d 3h 30m` (8h/day, 5d/week; also `1h30m` without spaces)
/// - `KEY-123 #comment Text until next #command or end of line`
/// - `KEY-123 #transition-slug` (e.g. `#in-review`, `#done`; numeric `#123` is ignored)
/// - The key may carry a leading `#`, as in `#KEY-123 #time 1h`
/// - Multiple commands per commit and multiple issue keys (on the same or separate lines).
pub fn parse_smart_commits(message: &str) -> Vec<SmartCommitCommand> {
    let mut order: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, SmartCommitCommand> = HashMap::new();
    let mut active_keys: Vec<String> = Vec::new();

    for raw_line in message.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        let raw_cmds = find_command_tokens(line, !active_keys.is_empty());
        let cmds = filter_comment_inline_tokens(line, raw_cmds);
        if cmds.is_empty() {
            // A line with issue keys but no #commands sets context for subsequent command-only lines.
            let line_keys = extract_issue_keys(line);
            if !line_keys.is_empty() {
                active_keys = line_keys;
            }
            continue;
        }

        // Issue keys appearing before the first #command on this line start a new target set.
        let prefix = &line[..cmds[0].start];
        let prefix_keys = extract_issue_keys(prefix);
        if !prefix_keys.is_empty() {
            active_keys = prefix_keys;
        }

        if active_keys.is_empty() {
            continue;
        }

        let mut line_time: Option<i32> = None;
        let mut line_comments: Vec<String> = Vec::new();
        let mut line_transition: Option<String> = None;

        for (idx, cmd) in cmds.iter().enumerate() {
            let arg_end = cmds.get(idx + 1).map(|next| next.start).unwrap_or(line.len());
            let arg_slice = line[cmd.end..arg_end].trim();

            match &cmd.kind {
                CommandKind::Time => {
                    if let Some(mins) = parse_duration_sequence(arg_slice) {
                        line_time = Some(line_time.unwrap_or(0).saturating_add(mins));
                    }
                }
                CommandKind::Comment => {
                    if !arg_slice.is_empty() {
                        line_comments.push(arg_slice.to_owned());
                    }
                }
                CommandKind::Transition(slug) => {
                    line_transition = Some(slug.clone());
                }
            }
        }

        if line_time.is_none() && line_comments.is_empty() && line_transition.is_none() {
            continue;
        }

        for key in &active_keys {
            let entry = by_key.entry(key.clone()).or_insert_with(|| {
                order.push(key.clone());
                SmartCommitCommand {
                    issue_key: key.clone(),
                    time_minutes: None,
                    comment: None,
                    transition_slug: None,
                }
            });

            if let Some(mins) = line_time {
                entry.time_minutes = Some(entry.time_minutes.unwrap_or(0).saturating_add(mins));
            }
            if !line_comments.is_empty() {
                let joined = line_comments.join("\n");
                match &mut entry.comment {
                    Some(existing) => {
                        existing.push('\n');
                        existing.push_str(&joined);
                    }
                    None => entry.comment = Some(joined),
                }
            }
            if let Some(ref slug) = line_transition {
                entry.transition_slug = Some(slug.clone());
            }
        }
    }

    order
        .into_iter()
        .filter_map(|key| by_key.remove(&key))
        .filter(|cmd| cmd.time_minutes.is_some() || cmd.comment.is_some() || cmd.transition_slug.is_some())
        .collect()
}

#[derive(Debug, Clone)]
enum CommandKind {
    Time,
    Comment,
    Transition(String),
}

#[derive(Debug, Clone)]
struct CommandToken {
    start: usize,
    end: usize,
    kind: CommandKind,
}

fn is_trailing_command_punct(b: u8) -> bool {
    matches!(b, b'.' | b',' | b';' | b':' | b'!' | b'?' | b')' | b']' | b'"' | b'\'')
}

/// `has_target` tells whether an earlier line already named the issue the commands apply to.
fn find_command_tokens(line: &str, has_target: bool) -> Vec<CommandToken> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            let tag_start = i + 1;
            if tag_start < len && bytes[tag_start].is_ascii_alphabetic() {
                let mut tag_end = tag_start + 1;
                while tag_end < len
                    && (bytes[tag_end].is_ascii_alphanumeric() || bytes[tag_end] == b'-' || bytes[tag_end] == b'_')
                {
                    tag_end += 1;
                }
                // Allow trailing sentence/clause punctuation (e.g. `#done.`, `#done,`, `#comment:`),
                // provided it terminates at whitespace or end-of-line (so `#foo.bar` and `#foo/bar` are ignored).
                let mut after_punct = tag_end;
                while after_punct < len && is_trailing_command_punct(bytes[after_punct]) {
                    after_punct += 1;
                }
                if is_issue_reference(line, i, tag_end, has_target) {
                    i = tag_end;
                    continue;
                }
                if after_punct == len || bytes[after_punct].is_ascii_whitespace() {
                    let tag = line[tag_start..tag_end].to_ascii_lowercase();
                    let kind = match tag.as_str() {
                        "time" => CommandKind::Time,
                        "comment" => CommandKind::Comment,
                        _ => CommandKind::Transition(tag),
                    };
                    tokens.push(CommandToken {
                        start: i,
                        end: after_punct,
                        kind,
                    });
                    i = after_punct;
                    continue;
                }
            }
        }
        i += 1;
    }

    tokens
}

/// Tells `#KAN-12` from a status command. In lowercase the two look alike (`#phase-2`), so it names an issue only
/// when no issue has been named yet.
fn is_issue_reference(line: &str, mark: usize, end: usize, has_target: bool) -> bool {
    let tag = &line[mark + 1..end];
    let keys = extract_issue_keys(&line[mark..end]);
    let is_key = matches!(keys.as_slice(), [key] if key.eq_ignore_ascii_case(tag));
    is_key
        && (!tag.bytes().any(|byte| byte.is_ascii_lowercase())
            || (!has_target && extract_issue_keys(&line[..mark]).is_empty()))
}

fn filter_comment_inline_tokens(line: &str, raw_tokens: Vec<CommandToken>) -> Vec<CommandToken> {
    if raw_tokens.is_empty() {
        return raw_tokens;
    }

    let n = raw_tokens.len();
    let mut valid_in_comment = vec![false; n];
    let mut next_valid_start = line.len();

    for j in (0..n).rev() {
        let tok = &raw_tokens[j];
        let is_valid = match &tok.kind {
            CommandKind::Comment => true,
            CommandKind::Time => {
                let arg = line[tok.end..next_valid_start].trim();
                parse_duration_sequence(arg).is_some()
            }
            CommandKind::Transition(_) => {
                let between = line[tok.end..next_valid_start].trim();
                between.is_empty()
            }
        };
        valid_in_comment[j] = is_valid;
        if is_valid {
            next_valid_start = tok.start;
        }
    }

    let mut out = Vec::with_capacity(n);
    let mut in_comment = false;
    for (j, tok) in raw_tokens.into_iter().enumerate() {
        if !in_comment {
            if matches!(tok.kind, CommandKind::Comment) {
                in_comment = true;
            }
            out.push(tok);
        } else if valid_in_comment[j] {
            if !matches!(tok.kind, CommandKind::Comment) {
                in_comment = false;
            }
            out.push(tok);
        }
    }
    out
}

const MAX_DURATION_MINUTES: i32 = 525_600;

/// Parses consecutive duration tokens at the start of `text`, e.g. `"1w 2d 3h 30m"`, `"1.5h"`, or `"1h30m"`.
/// Uses 8 hours/day and 5 days/week, and rejects negative or oversized (> 1 year) durations.
pub fn parse_duration_sequence(text: &str) -> Option<i32> {
    let mut total: i32 = 0;
    let mut matched_any = false;

    for word in text.split_whitespace() {
        let Some(mins) = parse_single_duration_word(word) else {
            break;
        };
        let next = total.checked_add(mins)?;
        if next > MAX_DURATION_MINUTES {
            return None;
        }
        total = next;
        matched_any = true;
    }

    if matched_any && total > 0 { Some(total) } else { None }
}

fn parse_single_duration_word(word: &str) -> Option<i32> {
    let bytes = word.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut i = 0;
    let mut total: i64 = 0;
    let mut any = false;

    while i < bytes.len() {
        let int_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == int_start {
            return None;
        }
        let whole: u64 = word[int_start..i].parse().ok()?;

        let mut frac_num: u64 = 0;
        let mut frac_den: u64 = 1;
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            let frac_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                if frac_den < 1_000_000 {
                    frac_num = frac_num * 10 + u64::from(bytes[i] - b'0');
                    frac_den *= 10;
                }
                i += 1;
            }
            if i == frac_start {
                return None;
            }
        }

        if i >= bytes.len() {
            return None;
        }
        let unit = bytes[i].to_ascii_lowercase();
        i += 1;

        let mult: u64 = match unit {
            b'w' => 5 * 8 * 60,
            b'd' => 8 * 60,
            b'h' => 60,
            b'm' => 1,
            _ => return None,
        };

        let whole_mins = whole.checked_mul(mult)?;
        let frac_mins = frac_num.checked_mul(mult)?.checked_add(frac_den / 2)? / frac_den;
        let mins = whole_mins.checked_add(frac_mins)?;
        if mins > MAX_DURATION_MINUTES as u64 {
            return None;
        }

        total = total.checked_add(i64::try_from(mins).ok()?)?;
        if total > i64::from(MAX_DURATION_MINUTES) {
            return None;
        }
        any = true;
    }

    if any { i32::try_from(total).ok() } else { None }
}
