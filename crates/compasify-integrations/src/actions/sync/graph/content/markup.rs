//! A deliberately closed Textile / Markdown subset. Never evaluate raw HTML,
//! macros or remote embeds. Unknown syntax stays escaped text. Only the
//! caller's local, scoped resolver can generate a link target.
use super::*;
use serde_json::json;

pub(super) fn convert(page: &Wiki<'_>, resolve: impl Fn(&str) -> Option<String>) -> laravel::Result<Value> {
    let mut nodes = Vec::new();
    let mut budget = 32_768usize;
    for line in page.text.lines() {
        let (level, body) = heading(line, page.format);
        let mut node = if level == 0 {
            json!({"type":"paragraph"})
        } else {
            json!({"type":"heading","attrs":{"level":level}})
        };
        let mut content = Vec::new();
        let mut rest = body;
        let mut literal = 0;
        while literal < rest.len() {
            let tail = &rest[literal..];
            // Bounded look-ahead also bounds the work on malformed markers.
            let token = &tail[..tail.floor_char_boundary(1024.min(tail.len()))];
            if let Some((n, item)) = span(token, page.format, &resolve) {
                if literal > 0 {
                    content.push(json!({"type":"text","text":&rest[..literal]}));
                }
                content.push(item);
                rest = &tail[n..];
                literal = 0;
                abort_unless(content.len() <= budget, 413)?;
            } else {
                literal += tail.chars().next().unwrap().len_utf8();
            }
        }
        if !rest.is_empty() {
            content.push(json!({"type":"text","text":rest}));
        }
        budget = budget.checked_sub(content.len()).or_abort(413)?;
        node["content"] = Value::Array(content);
        nodes.push(node);
    }
    Ok(tiptap::sanitize_doc_for_page(&json!({"type":"doc","content":nodes})))
}

fn heading(line: &str, format: Format) -> (usize, &str) {
    if format == Format::Markdown {
        let level = line.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&level) && line[level..].starts_with(' ') {
            return (level, &line[level + 1..]);
        }
    } else if let [b'h', n @ b'1'..=b'6', b'.', b' ', ..] = line.as_bytes() {
        return ((n - b'0') as usize, &line[4..]);
    }
    (0, line)
}

fn span(s: &str, format: Format, resolve: &impl Fn(&str) -> Option<String>) -> Option<(usize, Value)> {
    let link = |n: usize, label: &str, reference: &str| {
        if label.is_empty() {
            return None;
        }
        let mut text = json!({"type":"text","text":label});
        if let Some(href) = resolve(reference) {
            text["marks"] = json!([{"type":"link","attrs":{"href":href}}]);
        }
        Some((n, text))
    };
    if let Some(rest) = s.strip_prefix("[[") {
        let (spec, _) = rest.split_once("]]")?;
        let (reference, label) = spec.split_once('|').unwrap_or((spec, spec));
        return link(spec.len() + 4, label, reference);
    }
    if let Some(rest) = s.strip_prefix('#') {
        let n = rest.bytes().take_while(u8::is_ascii_digit).count();
        if n > 0 {
            return link(n + 1, &s[..=n], &s[..=n]);
        }
    }
    if format == Format::Markdown
        && let Some(rest) = s.strip_prefix('[')
    {
        let (label, tail) = rest.split_once("](")?;
        let (target, _) = tail.split_once(')')?;
        return link(label.len() + target.len() + 4, label, target);
    }
    if format == Format::Textile
        && let Some(rest) = s.strip_prefix('"')
    {
        let (label, tail) = rest.split_once("\":")?;
        let target = tail.split(char::is_whitespace).next()?;
        return link(label.len() + target.len() + 3, label, target);
    }
    let marks = if format == Format::Textile {
        [("*", "bold"), ("_", "italic"), ("@", "code")]
    } else {
        [("**", "bold"), ("*", "italic"), ("`", "code")]
    };
    for (marker, mark) in marks {
        if let Some(rest) = s.strip_prefix(marker)
            && let Some((label, _)) = rest.split_once(marker)
            && !label.trim().is_empty()
        {
            return Some((
                2 * marker.len() + label.len(),
                json!({"type":"text","text":label,"marks":[{"type":mark}]}),
            ));
        }
    }
    None
}
