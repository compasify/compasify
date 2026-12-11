use std::collections::HashMap;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use integration_sdk::{SdkError, SdkResult};
use jiff::Timestamp;
use serde_json::Value;

use crate::mime::{
    decode_rfc2047, extract_message_id_list, extract_subject_issue_key, fallback_message_id, html_to_plain_text,
    normalize_message_id, parse_address_list, parse_email_date_to_iso, parse_headers, parse_rfc5322_email,
    parse_single_address, strip_signatures_and_quotes,
};
use crate::types::{ExtractedAttachment, ParsedEmailDetail};

/// Normalizes an inbound email webhook payload from Mailgun, SendGrid, Postmark, Generic JSON,
/// or raw `.eml` (`message/rfc822`) into a [`ParsedEmailDetail`].
pub fn parse_inbound_mail_webhook(headers: &[(String, String)], body: &[u8]) -> SdkResult<ParsedEmailDetail> {
    if body.is_empty() {
        return Err(SdkError::InvalidConfig("empty inbound mail webhook payload".to_owned()));
    }

    let content_type = header_lookup(headers, "content-type")
        .unwrap_or("")
        .to_ascii_lowercase();
    let provider_hint = header_lookup(headers, "x-mail-provider")
        .or_else(|| header_lookup(headers, "x-webhook-provider"))
        .unwrap_or("")
        .to_ascii_lowercase();

    if content_type.contains("message/rfc822") || provider_hint == "eml" || provider_hint == "raw" {
        return parse_rfc5322_email(body);
    }

    let trimmed = trim_ascii(body);
    if content_type.contains("application/json") || content_type.contains("+json") || trimmed.starts_with(b"{") {
        let json: Value = serde_json::from_slice(trimmed)
            .map_err(|err| SdkError::InvalidConfig(format!("invalid JSON mail webhook payload: {err}")))?;
        return parse_json_webhook(&json, &provider_hint, body);
    }

    if content_type.contains("application/x-www-form-urlencoded") || looks_like_form_urlencoded(trimmed) {
        return parse_form_webhook(trimmed, &provider_hint, body);
    }

    if looks_like_rfc5322(trimmed) {
        return parse_rfc5322_email(body);
    }

    Err(SdkError::InvalidConfig(
        "unrecognized inbound mail webhook format; expected Postmark/Mailgun/SendGrid/Generic JSON, form-urlencoded, or raw .eml".to_owned(),
    ))
}

fn parse_json_webhook(v: &Value, provider_hint: &str, raw_body: &[u8]) -> SdkResult<ParsedEmailDetail> {
    // Allow raw `.eml` wrapped inside JSON
    if let Some(raw_eml) = json_str(v, &["raw_eml", "raw", "eml", "body_mime", "body-mime"])
        && looks_like_rfc5322(raw_eml.as_bytes())
    {
        return parse_rfc5322_email(raw_eml.as_bytes());
    }

    // Postmark inbound webhook JSON
    if provider_hint == "postmark"
        || v.get("FromFull").is_some()
        || v.get("TextBody").is_some()
        || v.get("MessageID").is_some()
        || v.get("StrippedTextReply").is_some()
    {
        return parse_postmark_json(v, raw_body);
    }

    // Mailgun JSON (flat or event-data)
    if provider_hint == "mailgun"
        || v.get("body-plain").is_some()
        || v.get("stripped-text").is_some()
        || v.get("message-headers").is_some()
        || v.get("event-data").is_some()
    {
        return parse_mailgun_json(v, raw_body);
    }

    // SendGrid JSON (when forwarded as JSON)
    if provider_hint == "sendgrid" || (v.get("headers").is_some() && v.get("envelope").is_some()) {
        return parse_sendgrid_json(v, raw_body);
    }

    parse_generic_json(v, raw_body)
}

fn parse_postmark_json(v: &Value, raw_body: &[u8]) -> SdkResult<ParsedEmailDetail> {
    let headers_map = extract_postmark_headers(v.get("Headers"));

    let message_id = headers_map
        .get("message-id")
        .and_then(|vals| vals.first())
        .map(|s| normalize_message_id(s))
        .or_else(|| json_str(v, &["MessageID", "MessageId", "message_id"]).map(normalize_message_id))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_message_id(raw_body));

    let in_reply_to = headers_map
        .get("in-reply-to")
        .and_then(|vals| vals.first())
        .and_then(|s| extract_message_id_list(s).into_iter().next());

    let mut references = Vec::new();
    if let Some(ref_vals) = headers_map.get("references") {
        for r in ref_vals {
            for id in extract_message_id_list(r) {
                if !references.contains(&id) {
                    references.push(id);
                }
            }
        }
    }
    if let Some(ref reply) = in_reply_to
        && !references.contains(reply)
    {
        references.push(reply.clone());
    }

    let (from_name, from_email) = if let Some(from_full) = v.get("FromFull") {
        let email = json_str(from_full, &["Email", "email"])
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let name = json_str(from_full, &["Name", "name"])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        if !email.is_empty() {
            (name, email)
        } else {
            json_str(v, &["From", "from"])
                .map(|s| parse_single_address(&decode_rfc2047(s)))
                .unwrap_or((None, String::new()))
        }
    } else {
        json_str(v, &["From", "from"])
            .map(|s| parse_single_address(&decode_rfc2047(s)))
            .unwrap_or((None, String::new()))
    };

    let mut to_addresses = extract_postmark_address_array(v.get("ToFull"));
    if to_addresses.is_empty()
        && let Some(to_raw) = json_str(v, &["To", "OriginalRecipient"])
    {
        to_addresses = parse_address_list(to_raw);
    }

    let mut cc_addresses = extract_postmark_address_array(v.get("CcFull"));
    if cc_addresses.is_empty()
        && let Some(cc_raw) = json_str(v, &["Cc"])
    {
        cc_addresses = parse_address_list(cc_raw);
    }

    let subject = json_str(v, &["Subject", "subject"])
        .map(|s| decode_rfc2047(s).trim().to_owned())
        .unwrap_or_default();
    let issue_key_hint = extract_subject_issue_key(&subject);

    let html_body = json_str(v, &["HtmlBody", "html_body"])
        .map(ToOwned::to_owned)
        .filter(|s| !s.trim().is_empty());

    let text_body = json_str(v, &["TextBody", "text_body"])
        .map(ToOwned::to_owned)
        .filter(|s| !s.is_empty())
        .or_else(|| html_body.as_deref().map(html_to_plain_text))
        .unwrap_or_default();

    let stripped_text_body = json_str(v, &["StrippedTextReply", "stripped_text_reply"])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| strip_signatures_and_quotes(&text_body));

    let received_at_iso = json_str(v, &["Date", "date"])
        .map(parse_email_date_to_iso)
        .unwrap_or_else(|| Timestamp::now().to_string());

    let attachments = parse_json_attachments(v.get("Attachments"));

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
        attachments,
    })
}

fn parse_mailgun_json(v: &Value, raw_body: &[u8]) -> SdkResult<ParsedEmailDetail> {
    // Support both flat Mailgun Routes JSON and Mailgun `event-data` envelope
    let root = v.get("event-data").unwrap_or(v);
    let msg_headers = root.get("message").and_then(|m| m.get("headers")).unwrap_or(root);

    let mut hdr_map = HashMap::<String, Vec<String>>::new();
    if let Some(arr) = root.get("message-headers").and_then(Value::as_array) {
        collect_mailgun_header_pairs(arr, &mut hdr_map);
    }

    let message_id = json_str(root, &["Message-Id", "message-id", "Message-ID"])
        .or_else(|| json_str(msg_headers, &["message-id", "Message-Id"]))
        .or_else(|| hdr_map.get("message-id").and_then(|v| v.first()).map(String::as_str))
        .map(normalize_message_id)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_message_id(raw_body));

    let in_reply_to = json_str(root, &["In-Reply-To", "in-reply-to"])
        .or_else(|| hdr_map.get("in-reply-to").and_then(|v| v.first()).map(String::as_str))
        .and_then(|s| extract_message_id_list(s).into_iter().next());

    let mut references = Vec::new();
    if let Some(raw_ref) = json_str(root, &["References", "references"])
        .or_else(|| hdr_map.get("references").and_then(|v| v.first()).map(String::as_str))
    {
        for id in extract_message_id_list(raw_ref) {
            if !references.contains(&id) {
                references.push(id);
            }
        }
    }
    if let Some(ref reply) = in_reply_to
        && !references.contains(reply)
    {
        references.push(reply.clone());
    }

    let from_raw = json_str(root, &["From", "from", "sender"])
        .or_else(|| json_str(msg_headers, &["from"]))
        .or_else(|| hdr_map.get("from").and_then(|v| v.first()).map(String::as_str))
        .unwrap_or("");
    let (from_name, from_email) = parse_single_address(&decode_rfc2047(from_raw));

    let to_raw = json_str(root, &["To", "to", "recipient"])
        .or_else(|| json_str(msg_headers, &["to"]))
        .or_else(|| hdr_map.get("to").and_then(|v| v.first()).map(String::as_str))
        .unwrap_or("");
    let to_addresses = parse_address_list(&decode_rfc2047(to_raw));

    let cc_raw = json_str(root, &["Cc", "cc"])
        .or_else(|| hdr_map.get("cc").and_then(|v| v.first()).map(String::as_str))
        .unwrap_or("");
    let cc_addresses = parse_address_list(&decode_rfc2047(cc_raw));

    let subject = json_str(root, &["Subject", "subject"])
        .or_else(|| json_str(msg_headers, &["subject"]))
        .or_else(|| hdr_map.get("subject").and_then(|v| v.first()).map(String::as_str))
        .map(|s| decode_rfc2047(s).trim().to_owned())
        .unwrap_or_default();
    let issue_key_hint = extract_subject_issue_key(&subject);

    let html_body = json_str(root, &["body-html", "stripped-html", "html"])
        .map(ToOwned::to_owned)
        .filter(|s| !s.trim().is_empty());

    let text_body = json_str(root, &["body-plain", "text"])
        .map(ToOwned::to_owned)
        .filter(|s| !s.is_empty())
        .or_else(|| json_str(root, &["stripped-text"]).map(ToOwned::to_owned))
        .or_else(|| html_body.as_deref().map(html_to_plain_text))
        .unwrap_or_default();

    let stripped_text_body = json_str(root, &["stripped-text"])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| strip_signatures_and_quotes(&text_body));

    let received_at_iso = json_str(root, &["Date", "date"])
        .or_else(|| hdr_map.get("date").and_then(|v| v.first()).map(String::as_str))
        .map(parse_email_date_to_iso)
        .or_else(|| {
            root.get("timestamp")
                .and_then(|t| {
                    t.as_i64()
                        .or_else(|| t.as_f64().map(|f| f as i64))
                        .or_else(|| t.as_str().and_then(|s| s.parse::<i64>().ok()))
                })
                .and_then(|secs| Timestamp::from_second(secs).ok())
                .map(|ts| ts.to_string())
        })
        .unwrap_or_else(|| Timestamp::now().to_string());

    let attachments = parse_json_attachments(root.get("attachments"));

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
        attachments,
    })
}

fn parse_sendgrid_json(v: &Value, raw_body: &[u8]) -> SdkResult<ParsedEmailDetail> {
    if let Some(raw_email) = json_str(v, &["email"])
        && looks_like_rfc5322(raw_email.as_bytes())
    {
        return parse_rfc5322_email(raw_email.as_bytes());
    }

    let raw_headers = json_str(v, &["headers"]).unwrap_or("");
    let hdr_map = parse_headers(raw_headers.as_bytes());

    build_from_headers_and_fields(
        &hdr_map,
        json_str(v, &["message_id", "message-id"]),
        json_str(v, &["in_reply_to", "in-reply-to"]),
        json_str(v, &["references"]),
        json_str(v, &["from"]),
        json_str(v, &["to"]),
        json_str(v, &["cc"]),
        json_str(v, &["subject"]),
        json_str(v, &["text"]),
        None,
        json_str(v, &["html"]),
        json_str(v, &["date"]),
        parse_json_attachments(v.get("attachments")),
        raw_body,
    )
}

fn parse_generic_json(v: &Value, raw_body: &[u8]) -> SdkResult<ParsedEmailDetail> {
    let message_id = json_str(v, &["message_id", "messageId", "Message-ID", "id"])
        .map(normalize_message_id)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_message_id(raw_body));

    let in_reply_to = json_str(v, &["in_reply_to", "inReplyTo", "In-Reply-To"])
        .and_then(|s| extract_message_id_list(s).into_iter().next());

    let mut references = Vec::new();
    if let Some(arr) = v.get("references").and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str() {
                let norm = normalize_message_id(s);
                if !norm.is_empty() && !references.contains(&norm) {
                    references.push(norm);
                }
            }
        }
    } else if let Some(s) = json_str(v, &["references", "References"]) {
        for id in extract_message_id_list(s) {
            if !references.contains(&id) {
                references.push(id);
            }
        }
    }
    if let Some(ref reply) = in_reply_to
        && !references.contains(reply)
    {
        references.push(reply.clone());
    }

    let (parsed_name, parsed_email) = json_str(v, &["from", "from_email", "sender"])
        .map(|s| parse_single_address(&decode_rfc2047(s)))
        .unwrap_or((None, String::new()));
    let from_name = json_str(v, &["from_name", "fromName", "sender_name"])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or(parsed_name);

    let to_addresses = extract_json_address_list(v, &["to", "to_addresses", "recipients"]);
    let cc_addresses = extract_json_address_list(v, &["cc", "cc_addresses"]);

    let subject = json_str(v, &["subject", "Subject"])
        .map(|s| decode_rfc2047(s).trim().to_owned())
        .unwrap_or_default();
    let issue_key_hint = extract_subject_issue_key(&subject);

    let html_body = json_str(v, &["html_body", "htmlBody", "html"])
        .map(ToOwned::to_owned)
        .filter(|s| !s.trim().is_empty());

    let text_body = json_str(v, &["text_body", "textBody", "text", "body"])
        .map(ToOwned::to_owned)
        .filter(|s| !s.is_empty())
        .or_else(|| html_body.as_deref().map(html_to_plain_text))
        .unwrap_or_default();

    let stripped_text_body = json_str(v, &["stripped_text_body", "stripped_text"])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| strip_signatures_and_quotes(&text_body));

    let received_at_iso = json_str(v, &["received_at_iso", "received_at", "date", "timestamp"])
        .map(parse_email_date_to_iso)
        .unwrap_or_else(|| Timestamp::now().to_string());

    let attachments = parse_json_attachments(v.get("attachments"));

    Ok(ParsedEmailDetail {
        uid: None,
        message_id,
        in_reply_to,
        references,
        from_email: parsed_email,
        from_name,
        to_addresses,
        cc_addresses,
        subject,
        issue_key_hint,
        text_body,
        stripped_text_body,
        html_body,
        received_at_iso,
        attachments,
    })
}

fn parse_form_webhook(trimmed: &[u8], provider_hint: &str, raw_body: &[u8]) -> SdkResult<ParsedEmailDetail> {
    let mut fields: HashMap<String, String> = HashMap::new();
    for (k, v) in url::form_urlencoded::parse(trimmed) {
        fields.insert(k.into_owned(), v.into_owned());
    }

    // Raw `.eml` inside SendGrid `email` or Mailgun `body-mime`
    if let Some(raw_eml) = fields.get("email").or_else(|| fields.get("body-mime"))
        && looks_like_rfc5322(raw_eml.as_bytes())
    {
        return parse_rfc5322_email(raw_eml.as_bytes());
    }

    let mut hdr_map = HashMap::<String, Vec<String>>::new();
    if let Some(raw_headers) = fields.get("headers") {
        hdr_map = parse_headers(raw_headers.as_bytes());
    }
    if let Some(mg_headers) = fields.get("message-headers")
        && let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(mg_headers)
    {
        collect_mailgun_header_pairs(&arr, &mut hdr_map);
    }

    let is_mailgun = provider_hint == "mailgun"
        || fields.contains_key("body-plain")
        || fields.contains_key("stripped-text")
        || fields.contains_key("message-headers")
        || fields.contains_key("sender");

    let text_override = if is_mailgun {
        fields
            .get("body-plain")
            .or_else(|| fields.get("stripped-text"))
            .or_else(|| fields.get("text"))
            .map(String::as_str)
    } else {
        fields
            .get("text")
            .or_else(|| fields.get("body-plain"))
            .map(String::as_str)
    };

    let stripped_override = fields.get("stripped-text").map(String::as_str);
    let html_override = fields
        .get("body-html")
        .or_else(|| fields.get("stripped-html"))
        .or_else(|| fields.get("html"))
        .map(String::as_str);

    let date_override = fields.get("Date").or_else(|| fields.get("date")).map(String::as_str);
    let ts_fallback = fields
        .get("timestamp")
        .and_then(|s| s.trim().parse::<i64>().ok())
        .and_then(|secs| Timestamp::from_second(secs).ok())
        .map(|ts| ts.to_string());

    let mut detail = build_from_headers_and_fields(
        &hdr_map,
        fields
            .get("Message-Id")
            .or_else(|| fields.get("message-id"))
            .or_else(|| fields.get("message_id"))
            .map(String::as_str),
        fields
            .get("In-Reply-To")
            .or_else(|| fields.get("in-reply-to"))
            .map(String::as_str),
        fields
            .get("References")
            .or_else(|| fields.get("references"))
            .map(String::as_str),
        fields
            .get("from")
            .or_else(|| fields.get("From"))
            .or_else(|| fields.get("sender"))
            .map(String::as_str),
        fields
            .get("to")
            .or_else(|| fields.get("To"))
            .or_else(|| fields.get("recipient"))
            .map(String::as_str),
        fields.get("cc").or_else(|| fields.get("Cc")).map(String::as_str),
        fields
            .get("subject")
            .or_else(|| fields.get("Subject"))
            .map(String::as_str),
        text_override,
        stripped_override,
        html_override,
        date_override,
        Vec::new(),
        raw_body,
    )?;

    if date_override.is_none()
        && !hdr_map.contains_key("date")
        && let Some(ts_iso) = ts_fallback
    {
        detail.received_at_iso = ts_iso;
    }

    Ok(detail)
}

#[allow(clippy::too_many_arguments)]
fn build_from_headers_and_fields(
    hdr_map: &HashMap<String, Vec<String>>,
    msg_id_field: Option<&str>,
    in_reply_to_field: Option<&str>,
    references_field: Option<&str>,
    from_field: Option<&str>,
    to_field: Option<&str>,
    cc_field: Option<&str>,
    subject_field: Option<&str>,
    text_field: Option<&str>,
    stripped_field: Option<&str>,
    html_field: Option<&str>,
    date_field: Option<&str>,
    attachments: Vec<ExtractedAttachment>,
    raw_body: &[u8],
) -> SdkResult<ParsedEmailDetail> {
    let message_id = msg_id_field
        .or_else(|| hdr_map.get("message-id").and_then(|v| v.first()).map(String::as_str))
        .map(normalize_message_id)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_message_id(raw_body));

    let in_reply_to = in_reply_to_field
        .or_else(|| hdr_map.get("in-reply-to").and_then(|v| v.first()).map(String::as_str))
        .and_then(|s| extract_message_id_list(s).into_iter().next());

    let mut references = Vec::new();
    if let Some(raw_ref) = references_field {
        for id in extract_message_id_list(raw_ref) {
            if !references.contains(&id) {
                references.push(id);
            }
        }
    }
    if let Some(hdr_refs) = hdr_map.get("references") {
        for raw_ref in hdr_refs {
            for id in extract_message_id_list(raw_ref) {
                if !references.contains(&id) {
                    references.push(id);
                }
            }
        }
    }
    if let Some(ref reply) = in_reply_to
        && !references.contains(reply)
    {
        references.push(reply.clone());
    }

    let from_raw = from_field
        .or_else(|| hdr_map.get("from").and_then(|v| v.first()).map(String::as_str))
        .unwrap_or("");
    let (from_name, from_email) = parse_single_address(&decode_rfc2047(from_raw));

    let to_raw = to_field
        .or_else(|| hdr_map.get("to").and_then(|v| v.first()).map(String::as_str))
        .unwrap_or("");
    let to_addresses = parse_address_list(&decode_rfc2047(to_raw));

    let cc_raw = cc_field
        .or_else(|| hdr_map.get("cc").and_then(|v| v.first()).map(String::as_str))
        .unwrap_or("");
    let cc_addresses = parse_address_list(&decode_rfc2047(cc_raw));

    let subject = subject_field
        .or_else(|| hdr_map.get("subject").and_then(|v| v.first()).map(String::as_str))
        .map(|s| decode_rfc2047(s).trim().to_owned())
        .unwrap_or_default();
    let issue_key_hint = extract_subject_issue_key(&subject);

    let html_body = html_field.map(ToOwned::to_owned).filter(|s| !s.trim().is_empty());

    let text_body = text_field
        .map(ToOwned::to_owned)
        .filter(|s| !s.is_empty())
        .or_else(|| html_body.as_deref().map(html_to_plain_text))
        .unwrap_or_default();

    let stripped_text_body = stripped_field
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| strip_signatures_and_quotes(&text_body));

    let received_at_iso = date_field
        .or_else(|| hdr_map.get("date").and_then(|v| v.first()).map(String::as_str))
        .map(parse_email_date_to_iso)
        .unwrap_or_else(|| Timestamp::now().to_string());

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
        attachments,
    })
}

fn collect_mailgun_header_pairs(arr: &[Value], map: &mut HashMap<String, Vec<String>>) {
    for pair in arr {
        if let Some(items) = pair.as_array()
            && items.len() >= 2
            && let (Some(k), Some(v)) = (items[0].as_str(), items[1].as_str())
        {
            map.entry(k.trim().to_ascii_lowercase())
                .or_default()
                .push(v.trim().to_owned());
        }
    }
}

fn extract_postmark_headers(val: Option<&Value>) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let Some(arr) = val.and_then(Value::as_array) else {
        return map;
    };
    for item in arr {
        if let (Some(name), Some(value)) = (
            item.get("Name").and_then(Value::as_str),
            item.get("Value").and_then(Value::as_str),
        ) {
            map.entry(name.trim().to_ascii_lowercase())
                .or_default()
                .push(value.trim().to_owned());
        }
    }
    map
}

fn extract_postmark_address_array(val: Option<&Value>) -> Vec<String> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        if let Some(email) = item.get("Email").and_then(Value::as_str) {
            let norm = email.trim().to_ascii_lowercase();
            if !norm.is_empty() && !out.contains(&norm) {
                out.push(norm);
            }
        }
    }
    out
}

fn extract_json_address_list(v: &Value, keys: &[&str]) -> Vec<String> {
    for key in keys {
        if let Some(val) = v.get(*key) {
            if let Some(s) = val.as_str() {
                return parse_address_list(&decode_rfc2047(s));
            }
            if let Some(arr) = val.as_array() {
                let mut out = Vec::new();
                for item in arr {
                    if let Some(s) = item.as_str() {
                        for addr in parse_address_list(&decode_rfc2047(s)) {
                            if !out.contains(&addr) {
                                out.push(addr);
                            }
                        }
                    } else if let Some(email) = json_str(item, &["email", "Email"]) {
                        let norm = email.trim().to_ascii_lowercase();
                        if !norm.is_empty() && !out.contains(&norm) {
                            out.push(norm);
                        }
                    }
                }
                return out;
            }
        }
    }
    Vec::new()
}

fn parse_json_attachments(val: Option<&Value>) -> Vec<ExtractedAttachment> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        let filename = json_str(item, &["Name", "filename", "name"])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("attachment.bin")
            .to_owned();
        let content_type = json_str(item, &["ContentType", "content_type", "type"])
            .unwrap_or("application/octet-stream")
            .to_ascii_lowercase();
        let content_id = json_str(item, &["ContentID", "content_id"])
            .map(normalize_message_id)
            .filter(|s| !s.is_empty());

        let bytes = json_str(item, &["Content", "content_base64", "content", "data"])
            .and_then(|b64| {
                let cleaned: Vec<u8> = b64.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
                STANDARD.decode(&cleaned).ok()
            })
            .unwrap_or_default();

        let size_bytes = bytes.len();
        out.push(ExtractedAttachment {
            filename,
            content_type,
            content_id: content_id.clone(),
            is_inline: content_id.is_some(),
            size_bytes,
            bytes,
        });
    }
    out
}

fn json_str<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(s) = v.get(*key).and_then(Value::as_str) {
            return Some(s);
        }
    }
    None
}

fn header_lookup<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn trim_ascii(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |p| p + 1);
    &bytes[start..end]
}

fn looks_like_form_urlencoded(trimmed: &[u8]) -> bool {
    if trimmed.starts_with(b"{") || trimmed.starts_with(b"<") || looks_like_rfc5322(trimmed) {
        return false;
    }
    let s = std::str::from_utf8(trimmed).unwrap_or("");
    s.contains('=') && (s.contains('&') || !s.contains('\n'))
}

fn looks_like_rfc5322(trimmed: &[u8]) -> bool {
    let preview = String::from_utf8_lossy(&trimmed[..trimmed.len().min(512)]);
    for line in preview.lines().take(8) {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("from:")
            || lower.starts_with("subject:")
            || lower.starts_with("message-id:")
            || lower.starts_with("mime-version:")
            || lower.starts_with("received:")
            || lower.starts_with("return-path:")
            || lower.starts_with("content-type:")
        {
            return true;
        }
    }
    false
}
