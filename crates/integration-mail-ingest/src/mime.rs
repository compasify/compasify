use std::collections::HashMap;

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};
use integration_sdk::{SdkError, SdkResult};
use jiff::Timestamp;
use jiff::fmt::rfc2822::DateTimeParser;

use crate::types::{ExtractedAttachment, ParsedEmailDetail};

const MAX_MIME_DEPTH: usize = 16;

/// Parses a raw RFC 5322 / MIME email message into a structured [`ParsedEmailDetail`].
pub fn parse_rfc5322_email(raw: &[u8]) -> SdkResult<ParsedEmailDetail> {
    if raw.is_empty() {
        return Err(SdkError::InvalidConfig("empty RFC 5322 email payload".to_owned()));
    }

    let (raw_headers, body_bytes) = split_headers_and_body(raw);
    let headers = parse_headers(raw_headers);

    let message_id = header_first(&headers, "message-id")
        .map(|v| normalize_message_id(&v))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| fallback_message_id(raw));

    let in_reply_to = header_first(&headers, "in-reply-to")
        .and_then(|v| extract_message_id_list(&v).into_iter().next())
        .filter(|v| !v.is_empty());

    let mut references = Vec::new();
    for raw_ref in header_all(&headers, "references") {
        for id in extract_message_id_list(&raw_ref) {
            if !id.is_empty() && !references.contains(&id) {
                references.push(id);
            }
        }
    }
    if let Some(ref reply_id) = in_reply_to
        && !references.contains(reply_id)
    {
        references.push(reply_id.clone());
    }

    let (from_name, from_email) = header_first(&headers, "from")
        .or_else(|| header_first(&headers, "sender"))
        .map(|v| parse_single_address(&decode_rfc2047(&v)))
        .unwrap_or((None, String::new()));

    let mut to_addresses = Vec::new();
    for v in header_all(&headers, "to") {
        for addr in parse_address_list(&decode_rfc2047(&v)) {
            if !to_addresses.contains(&addr) {
                to_addresses.push(addr);
            }
        }
    }

    let mut cc_addresses = Vec::new();
    for v in header_all(&headers, "cc") {
        for addr in parse_address_list(&decode_rfc2047(&v)) {
            if !cc_addresses.contains(&addr) {
                cc_addresses.push(addr);
            }
        }
    }

    let subject = header_first(&headers, "subject")
        .map(|v| decode_rfc2047(&v).trim().to_owned())
        .unwrap_or_default();
    let issue_key_hint = extract_subject_issue_key(&subject);

    let received_at_iso = header_first(&headers, "date")
        .map(|d| parse_email_date_to_iso(&d))
        .unwrap_or_else(|| Timestamp::now().to_string());

    let mut collector = MimeCollector::default();
    walk_mime_entity(&headers, body_bytes, 0, &mut collector);

    let text_body = if let Some(plain) = collector.text_parts.into_iter().next() {
        plain
    } else if let Some(html) = collector.html_parts.first() {
        html_to_plain_text(html)
    } else {
        String::new()
    };

    let html_body = collector.html_parts.into_iter().next();
    let stripped_text_body = strip_signatures_and_quotes(&text_body);

    Ok(ParsedEmailDetail {
        uid: None,
        message_id,
        in_reply_to,
        references,
        from_email,
        from_name,
        to_addresses,
        cc_addresses,
        subject,
        issue_key_hint,
        text_body,
        stripped_text_body,
        html_body,
        received_at_iso,
        attachments: collector.attachments,
    })
}

#[derive(Default)]
struct MimeCollector {
    text_parts: Vec<String>,
    html_parts: Vec<String>,
    attachments: Vec<ExtractedAttachment>,
}

fn walk_mime_entity(headers: &HashMap<String, Vec<String>>, body_bytes: &[u8], depth: usize, out: &mut MimeCollector) {
    if depth >= MAX_MIME_DEPTH {
        return;
    }

    let ct_raw = header_first(headers, "content-type").unwrap_or_else(|| "text/plain; charset=utf-8".to_owned());
    let (media_type, ct_params) = parse_header_params(&ct_raw);
    let media_lower = media_type.to_ascii_lowercase();

    if media_lower.starts_with("multipart/")
        && let Some(boundary) = ct_params.get("boundary").filter(|b| !b.is_empty())
    {
        for part_bytes in split_multipart_parts(body_bytes, boundary) {
            let (part_hdr_bytes, part_body) = split_headers_and_body(part_bytes);
            let part_headers = parse_headers(part_hdr_bytes);
            walk_mime_entity(&part_headers, part_body, depth + 1, out);
        }
        return;
    }

    let cte = header_first(headers, "content-transfer-encoding")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let decoded_bytes = decode_transfer_encoding(body_bytes, &cte);

    if media_lower == "message/rfc822" {
        let (nested_hdr_bytes, nested_body) = split_headers_and_body(&decoded_bytes);
        let nested_headers = parse_headers(nested_hdr_bytes);
        walk_mime_entity(&nested_headers, nested_body, depth + 1, out);
        return;
    }

    let cd_raw = header_first(headers, "content-disposition").unwrap_or_default();
    let (disposition, cd_params) = parse_header_params(&cd_raw);
    let disposition_lower = disposition.to_ascii_lowercase();

    let raw_filename = cd_params.get("filename").or_else(|| ct_params.get("name")).cloned();
    let content_id = header_first(headers, "content-id")
        .map(|v| normalize_message_id(&v))
        .filter(|v| !v.is_empty());

    let is_explicit_attachment = disposition_lower == "attachment"
        || (disposition_lower == "inline" && raw_filename.is_some())
        || (raw_filename.is_some() && !matches!(media_lower.as_str(), "text/plain" | "text/html"));

    if is_explicit_attachment || !matches!(media_lower.as_str(), "text/plain" | "text/html") {
        let filename = raw_filename
            .map(|f| sanitize_filename(&decode_rfc2047(&f)))
            .filter(|f| !f.is_empty())
            .unwrap_or_else(|| default_filename_for_mime(&media_lower));
        let size_bytes = decoded_bytes.len();
        out.attachments.push(ExtractedAttachment {
            filename,
            content_type: media_lower,
            content_id,
            is_inline: disposition_lower == "inline",
            size_bytes,
            bytes: decoded_bytes,
        });
        return;
    }

    let charset = ct_params.get("charset").map(String::as_str).unwrap_or("utf-8");
    let text = decode_text_with_charset(&decoded_bytes, charset);

    if media_lower == "text/html" {
        out.html_parts.push(text);
    } else {
        out.text_parts.push(text);
    }
}

/// Splits raw RFC 5322 bytes into `(header_bytes, body_bytes)` at the first blank line.
pub(crate) fn split_headers_and_body(raw: &[u8]) -> (&[u8], &[u8]) {
    let mut i = 0;
    while i < raw.len() {
        if i + 3 < raw.len() && &raw[i..i + 4] == b"\r\n\r\n" {
            return (&raw[..i], &raw[i + 4..]);
        }
        if i + 1 < raw.len() && &raw[i..i + 2] == b"\n\n" {
            return (&raw[..i], &raw[i + 2..]);
        }
        // Empty header section if message begins directly with a blank line
        if i == 0 && raw.starts_with(b"\r\n") {
            return (&[], &raw[2..]);
        }
        if i == 0 && raw.starts_with(b"\n") {
            return (&[], &raw[1..]);
        }
        i += 1;
    }
    (raw, &[])
}

/// Parses and unfolds RFC 5322 header lines into a lowercase-keyed map.
pub(crate) fn parse_headers(raw_headers: &[u8]) -> HashMap<String, Vec<String>> {
    let text = String::from_utf8_lossy(raw_headers);
    let mut unfolded_lines: Vec<String> = Vec::new();

    for raw_line in text.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.is_empty() {
            continue;
        }
        if (line.starts_with(' ') || line.starts_with('\t'))
            && let Some(last) = unfolded_lines.last_mut()
        {
            last.push(' ');
            last.push_str(line.trim_start_matches([' ', '\t']));
            continue;
        }
        unfolded_lines.push(line.to_owned());
    }

    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for line in unfolded_lines {
        if let Some((name, val)) = line.split_once(':') {
            let key = name.trim().to_ascii_lowercase();
            if !key.is_empty() {
                map.entry(key).or_default().push(val.trim().to_owned());
            }
        }
    }
    map
}

fn header_first(headers: &HashMap<String, Vec<String>>, name: &str) -> Option<String> {
    headers.get(&name.to_ascii_lowercase()).and_then(|v| v.first()).cloned()
}

fn header_all(headers: &HashMap<String, Vec<String>>, name: &str) -> Vec<String> {
    headers.get(&name.to_ascii_lowercase()).cloned().unwrap_or_default()
}

/// Parses a structured header value like `multipart/mixed; boundary="abc"; charset=utf-8`.
fn parse_header_params(raw: &str) -> (String, HashMap<String, String>) {
    let parts = split_semicolon_respecting_quotes(raw);
    let main_val = parts.first().map(|s| s.trim().to_owned()).unwrap_or_default();
    let mut params = HashMap::new();

    for param in parts.into_iter().skip(1) {
        let Some((k, v)) = param.split_once('=') else {
            continue;
        };
        let key_raw = k.trim().to_ascii_lowercase();
        let val_trimmed = v.trim();
        let val_unquoted = strip_quotes(val_trimmed);

        if let Some(base_key) = key_raw.strip_suffix('*') {
            // RFC 2231 basic charset'lang'percent-encoded support
            let decoded = decode_rfc2231_value(&val_unquoted);
            params.entry(base_key.to_owned()).or_insert(decoded);
        } else {
            params.insert(key_raw, val_unquoted);
        }
    }

    (main_val, params)
}

fn split_semicolon_respecting_quotes(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut escaped = false;

    for ch in input.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            current.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            current.push(ch);
            continue;
        }
        if ch == ';' && !in_quotes {
            out.push(std::mem::take(&mut current));
            continue;
        }
        current.push(ch);
    }
    if !current.is_empty() || out.is_empty() {
        out.push(current);
    }
    out
}

fn strip_quotes(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\'
                && let Some(next) = chars.next()
            {
                out.push(next);
                continue;
            }
            out.push(ch);
        }
        out
    } else {
        trimmed.to_owned()
    }
}

fn decode_rfc2231_value(raw: &str) -> String {
    // Format: charset'lang'value
    let parts: Vec<&str> = raw.splitn(3, '\'').collect();
    let (charset, encoded) = if parts.len() == 3 {
        (parts[0], parts[2])
    } else {
        ("utf-8", raw)
    };
    let bytes = percent_decode_bytes(encoded.as_bytes());
    decode_text_with_charset(&bytes, charset)
}

fn percent_decode_bytes(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'%'
            && i + 2 < input.len()
            && let (Some(hi), Some(lo)) = (hex_val(input[i + 1]), hex_val(input[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(input[i]);
        i += 1;
    }
    out
}

fn split_multipart_parts<'a>(body: &'a [u8], boundary: &str) -> Vec<&'a [u8]> {
    let delim = format!("--{boundary}");
    let delim_bytes = delim.as_bytes();
    let mut parts = Vec::new();

    // Find line boundaries while tracking offsets in `body`
    let mut lines: Vec<(usize, usize, usize)> = Vec::new(); // (line_start, line_end_no_eol, next_line_start)
    let mut pos = 0;
    while pos <= body.len() {
        if pos == body.len() {
            break;
        }
        let line_start = pos;
        let mut line_end = pos;
        while line_end < body.len() && body[line_end] != b'\n' {
            line_end += 1;
        }
        let next_start = if line_end < body.len() {
            line_end + 1
        } else {
            body.len()
        };
        let clean_end = if line_end > line_start && body[line_end - 1] == b'\r' {
            line_end - 1
        } else {
            line_end
        };
        lines.push((line_start, clean_end, next_start));
        pos = next_start;
    }

    let mut current_part_start: Option<usize> = None;
    for (line_start, clean_end, next_start) in lines {
        let line = &body[line_start..clean_end];
        let trimmed_line = trim_trailing_ows(line);

        if trimmed_line.starts_with(delim_bytes) {
            let tail = &trimmed_line[delim_bytes.len()..];
            let is_closing = tail == b"--";
            let is_boundary = tail.is_empty() || is_closing;

            if is_boundary {
                if let Some(start) = current_part_start {
                    // Trim trailing CRLF or LF that precedes the boundary delimiter
                    let mut end = line_start;
                    if end >= 2 && &body[end - 2..end] == b"\r\n" {
                        end -= 2;
                    } else if end >= 1 && body[end - 1] == b'\n' {
                        end -= 1;
                    }
                    if end >= start {
                        parts.push(&body[start..end]);
                    }
                }
                if is_closing {
                    break;
                }
                current_part_start = Some(next_start);
            }
        }
    }

    parts
}

fn trim_trailing_ows(mut s: &[u8]) -> &[u8] {
    while let Some(&last) = s.last() {
        if last == b' ' || last == b'\t' {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

/// Decodes RFC 2047 encoded-words (`=?charset?B?...?=` and `=?charset?Q?...?=`) inside header values.
pub fn decode_rfc2047(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let mut prev_was_encoded = false;

    while let Some(start_idx) = rest.find("=?") {
        let before = &rest[..start_idx];
        let only_ows = before.chars().all(|c| c == ' ' || c == '\t' || c == '\r' || c == '\n');
        if !(prev_was_encoded && only_ows) {
            out.push_str(before);
        }

        let after_prefix = &rest[start_idx + 2..];
        if let Some((decoded, consumed)) = try_parse_encoded_word(after_prefix) {
            out.push_str(&decoded);
            rest = &after_prefix[consumed..];
            prev_was_encoded = true;
        } else {
            out.push_str("=?");
            rest = after_prefix;
            prev_was_encoded = false;
        }
    }

    out.push_str(rest);
    out
}

fn try_parse_encoded_word(after_prefix: &str) -> Option<(String, usize)> {
    let q1 = after_prefix.find('?')?;
    let charset = &after_prefix[..q1];
    if charset.is_empty() || charset.contains(char::is_whitespace) {
        return None;
    }

    let after_q1 = &after_prefix[q1 + 1..];
    let q2 = after_q1.find('?')?;
    let encoding = &after_q1[..q2];
    if encoding.len() != 1 {
        return None;
    }

    let after_q2 = &after_q1[q2 + 1..];
    let end = after_q2.find("?=")?;
    let payload = &after_q2[..end];
    if payload.chars().any(char::is_whitespace) {
        return None;
    }

    let decoded_bytes = match encoding.to_ascii_uppercase().as_str() {
        "B" => decode_base64_tolerant(payload.as_bytes())?,
        "Q" => decode_quoted_printable(payload.as_bytes(), true),
        _ => return None,
    };

    let decoded_str = decode_text_with_charset(&decoded_bytes, charset);
    let consumed = q1 + 1 + q2 + 1 + end + 2;
    Some((decoded_str, consumed))
}

fn decode_transfer_encoding(body: &[u8], cte: &str) -> Vec<u8> {
    match cte {
        "base64" => decode_base64_tolerant(body).unwrap_or_else(|| body.to_vec()),
        "quoted-printable" => decode_quoted_printable(body, false),
        _ => body.to_vec(),
    }
}

fn decode_base64_tolerant(input: &[u8]) -> Option<Vec<u8>> {
    let cleaned: Vec<u8> = input.iter().copied().filter(|b| !b.is_ascii_whitespace()).collect();
    if cleaned.is_empty() {
        return Some(Vec::new());
    }
    if let Ok(bytes) = STANDARD.decode(&cleaned) {
        return Some(bytes);
    }
    let unpadded = cleaned.split(|&b| b == b'=').next().unwrap_or(&cleaned);
    STANDARD_NO_PAD.decode(unpadded).ok()
}

fn decode_quoted_printable(input: &[u8], rfc2047_q: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;

    while i < input.len() {
        let b = input[i];
        if rfc2047_q && b == b'_' {
            out.push(b' ');
            i += 1;
            continue;
        }

        if b == b'=' {
            // Soft line break: '=' followed by optional spaces/tabs then CRLF or LF
            if !rfc2047_q {
                let mut j = i + 1;
                while j < input.len() && (input[j] == b' ' || input[j] == b'\t') {
                    j += 1;
                }
                if j < input.len() && input[j] == b'\n' {
                    i = j + 1;
                    continue;
                }
                if j + 1 < input.len() && input[j] == b'\r' && input[j + 1] == b'\n' {
                    i = j + 2;
                    continue;
                }
            }

            if i + 2 < input.len()
                && let (Some(hi), Some(lo)) = (hex_val(input[i + 1]), hex_val(input[i + 2]))
            {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }

        out.push(b);
        i += 1;
    }

    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode_text_with_charset(bytes: &[u8], charset: &str) -> String {
    let lower = charset.trim().to_ascii_lowercase();
    match lower.as_str() {
        "" | "utf-8" | "utf8" | "us-ascii" | "ascii" => String::from_utf8_lossy(bytes).into_owned(),
        "iso-8859-1" | "iso_8859-1" | "latin1" | "latin-1" => bytes.iter().map(|&b| b as char).collect(),
        "windows-1252" | "cp1252" => bytes.iter().map(|&b| decode_cp1252_byte(b)).collect(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn decode_cp1252_byte(b: u8) -> char {
    match b {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        _ => b as char,
    }
}

/// Normalizes an RFC 5322 Message-ID by trimming whitespace and stripping enclosing `<...>`.
pub fn normalize_message_id(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim()
        .to_owned()
}

/// Extracts all normalized Message-ID tokens from `In-Reply-To` or `References` headers.
pub fn extract_message_id_list(raw: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = raw.trim();

    if rest.contains('<') {
        while let Some(open) = rest.find('<') {
            let after_open = &rest[open + 1..];
            if let Some(close) = after_open.find('>') {
                let id = after_open[..close].trim();
                if !id.is_empty() && !ids.iter().any(|existing| existing == id) {
                    ids.push(id.to_owned());
                }
                rest = &after_open[close + 1..];
            } else {
                break;
            }
        }
    } else {
        for token in rest.split_whitespace() {
            let id = normalize_message_id(token);
            if !id.is_empty() && !ids.contains(&id) {
                ids.push(id);
            }
        }
    }

    ids
}

/// Parses a single address like `"Alice Smith" <alice@example.com>` into `(display_name, email)`.
pub fn parse_single_address(raw: &str) -> (Option<String>, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, String::new());
    }

    if let (Some(open), Some(close)) = (trimmed.rfind('<'), trimmed.rfind('>'))
        && open < close
    {
        let email = trimmed[open + 1..close].trim().to_ascii_lowercase();
        let name_part = strip_quotes(trimmed[..open].trim());
        let name = if name_part.is_empty() { None } else { Some(name_part) };
        return (name, email);
    }

    // Fallback: raw email address possibly with comments
    let cleaned = trimmed.trim_matches(|c| c == '<' || c == '>' || c == '"').trim();
    (None, cleaned.to_ascii_lowercase())
}

/// Parses a comma-separated recipient address list (`To`, `Cc`), respecting quoted display names.
pub fn parse_address_list(raw: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut angle_depth = 0usize;

    for ch in raw.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                current.push(ch);
            }
            '<' if !in_quotes => {
                angle_depth += 1;
                current.push(ch);
            }
            '>' if !in_quotes && angle_depth > 0 => {
                angle_depth -= 1;
                current.push(ch);
            }
            ',' if !in_quotes && angle_depth == 0 => {
                let (_, email) = parse_single_address(&current);
                if !email.is_empty() && !items.contains(&email) {
                    items.push(email);
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    let (_, email) = parse_single_address(&current);
    if !email.is_empty() && !items.contains(&email) {
        items.push(email);
    }

    items
}

/// Parses an RFC 2822 / RFC 5322 or ISO-8601 date string into RFC 3339 UTC/offset string.
pub fn parse_email_date_to_iso(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Timestamp::now().to_string();
    }

    if let Ok(ts) = trimmed.parse::<Timestamp>() {
        return ts.to_string();
    }

    if let Ok(zdt) = DateTimeParser::new().parse_zoned_datetime(trimmed) {
        return zdt.timestamp().to_string();
    }

    if let Ok(ts) = DateTimeParser::new().parse_timestamp(trimmed) {
        return ts.to_string();
    }

    Timestamp::now().to_string()
}

/// Strips email reply quotes (`On ... wrote:`, `-----Original Message-----`, `From: ... Sent:`,
/// `>` quoted lines) and standard signature delimiters (`-- `) from a plain-text email body.
pub fn strip_signatures_and_quotes(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut kept: Vec<&str> = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        // Standard RFC 3676 signature delimiter "-- " or bare "--"
        if line == "-- " || line.trim_end() == "--" {
            break;
        }

        // Outlook / common quote separators
        if trimmed.eq_ignore_ascii_case("-----Original Message-----")
            || trimmed.eq_ignore_ascii_case("----- Original Message -----")
            || (trimmed.len() >= 10 && trimmed.chars().all(|c| c == '_'))
        {
            break;
        }

        // Single-line "On <date>, <person> wrote:" or Vietnamese "Vào <date>, <person> đã viết:"
        if is_on_wrote_line(trimmed) {
            break;
        }

        // Two-line wrapped "On <date> ... <email>\nwrote:"
        if i + 1 < lines.len()
            && (trimmed.starts_with("On ") || trimmed.starts_with("Vào "))
            && (lines[i + 1].trim() == "wrote:" || lines[i + 1].trim() == "đã viết:")
        {
            break;
        }

        // Outlook reply block: "From: ..." followed within 3 lines by "Sent:" / "Date:" / "To:" / "Subject:"
        if trimmed.starts_with("From:") && looks_like_reply_header_block(&lines[i + 1..]) {
            break;
        }

        // Skip quoted '>' lines
        if trimmed.starts_with('>') {
            i += 1;
            continue;
        }

        kept.push(line.trim_end());
        i += 1;
    }

    // Trim leading/trailing empty lines and collapse runs of >2 blank lines
    while kept.first().is_some_and(|l| l.trim().is_empty()) {
        kept.remove(0);
    }
    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }

    let mut out = Vec::with_capacity(kept.len());
    let mut consecutive_empty = 0usize;
    for line in kept {
        if line.trim().is_empty() {
            consecutive_empty += 1;
            if consecutive_empty <= 1 {
                out.push("");
            }
        } else {
            consecutive_empty = 0;
            out.push(line);
        }
    }

    out.join("\n")
}

fn is_on_wrote_line(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    (trimmed.starts_with("On ") && lower.ends_with("wrote:"))
        || (trimmed.starts_with("Vào ") && lower.ends_with("đã viết:"))
}

fn looks_like_reply_header_block(following: &[&str]) -> bool {
    let window = following.iter().take(4);
    let mut matches = 0usize;
    for line in window {
        let t = line.trim();
        if t.starts_with("Sent:") || t.starts_with("Date:") || t.starts_with("To:") || t.starts_with("Subject:") {
            matches += 1;
        }
    }
    matches >= 2
}

/// Extracts an issue key from a bracketed tag like `[KEY-123]` in an email subject.
pub fn extract_subject_issue_key(subject: &str) -> Option<String> {
    let mut rest = subject;
    while let Some(open) = rest.find('[') {
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find(']') else {
            break;
        };
        let inner = after_open[..close].trim();
        for token in inner.split_whitespace() {
            let candidate = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
            if is_valid_issue_key(candidate) {
                return Some(candidate.to_owned());
            }
        }
        rest = &after_open[close + 1..];
    }
    None
}

fn is_valid_issue_key(candidate: &str) -> bool {
    let Some((prefix, num)) = candidate.split_once('-') else {
        return false;
    };
    if !(2..=10).contains(&prefix.len()) || num.is_empty() {
        return false;
    }
    let mut chars = prefix.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    if !chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
        return false;
    }
    num.chars().all(|c| c.is_ascii_digit())
}

/// Deterministic fallback Message-ID using 128-bit FNV-1a over the raw input bytes.
pub(crate) fn fallback_message_id(seed: &[u8]) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for &b in seed {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x0100_0000_01b3);
        h2 = h2.wrapping_mul(0x0100_0000_01b3);
        h2 ^= u64::from(b.wrapping_add(0x5a));
    }
    format!("no-msgid-{h1:016x}{h2:016x}@compasify.local")
}

/// Best-effort conversion from HTML body to readable plain text when an email has no `text/plain` part.
pub fn html_to_plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();
    let mut skip_style_or_script = false;

    for ch in html.chars() {
        if in_tag {
            if ch == '>' {
                in_tag = false;
                let tag_lower = tag_buf.trim().to_ascii_lowercase();
                let tag_name = tag_lower.split_whitespace().next().unwrap_or("");
                match tag_name {
                    "script" | "style" => skip_style_or_script = true,
                    "/script" | "/style" => skip_style_or_script = false,
                    "br" | "br/" | "/p" | "/div" | "/li" | "/tr" | "/h1" | "/h2" | "/h3" | "/h4" | "/h5" | "/h6"
                        if !out.ends_with('\n') =>
                    {
                        out.push('\n');
                    }
                    _ => {}
                }
                tag_buf.clear();
            } else {
                tag_buf.push(ch);
            }
            continue;
        }

        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
            continue;
        }

        if !skip_style_or_script {
            out.push(ch);
        }
    }

    decode_basic_html_entities(&out).trim().to_owned()
}

pub(crate) fn decode_basic_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';')
            && semi <= 10
        {
            let entity = &after[..semi];
            let replacement = match entity {
                "amp" => Some("&".to_owned()),
                "lt" => Some("<".to_owned()),
                "gt" => Some(">".to_owned()),
                "quot" => Some("\"".to_owned()),
                "apos" | "#39" | "#x27" => Some("'".to_owned()),
                "nbsp" => Some(" ".to_owned()),
                "mdash" => Some("—".to_owned()),
                "ndash" => Some("–".to_owned()),
                s if s.starts_with("#x") || s.starts_with("#X") => u32::from_str_radix(&s[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                s if s.starts_with('#') => s[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                _ => None,
            };
            if let Some(rep) = replacement {
                out.push_str(&rep);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn sanitize_filename(raw: &str) -> String {
    let basename = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    basename
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && *c != '\\')
        .collect()
}

fn default_filename_for_mime(mime: &str) -> String {
    let ext = match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "application/pdf" => "pdf",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "application/json" => "json",
        _ => "bin",
    };
    format!("attachment.{ext}")
}
