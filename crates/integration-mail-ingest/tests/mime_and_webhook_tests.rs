use base64::{Engine as _, engine::general_purpose::STANDARD};
use integration_mail_ingest::{
    decode_rfc2047, extract_subject_issue_key, parse_inbound_mail_webhook, parse_rfc5322_email,
    strip_signatures_and_quotes,
};
use integration_sdk::SdkError;

#[test]
fn parses_plain_rfc5322_with_threading_and_rfc2047() {
    let raw = concat!(
        "Message-ID: <reply-999@mail.example.com>\r\n",
        "In-Reply-To: <compasify-issue-42-01J@compasify.local>\r\n",
        "References: <root-1@compasify.local> <compasify-issue-42-01J@compasify.local>\r\n",
        "From: =?UTF-8?B?Tmd1eeG7hW4gVsSDbiBB?= <nguyenvana@example.com>\r\n",
        "To: support@compasify.local, \"Triage\" <triage@compasify.local>\r\n",
        "Cc: dev@example.com\r\n",
        "Subject: Re: [PROJ-42] =?UTF-8?Q?L=E1=BB=97i_=C4=91=C4=83ng_nh=E1=BA=ADp?=\r\n",
        "Date: Thu, 10 Dec 2026 21:18:11 +0000\r\n",
        "Content-Type: text/plain; charset=utf-8\r\n",
        "\r\n",
        "We reproduced this on staging.\r\n",
        "\r\n",
        "-- \r\n",
        "Alice\r\n",
        "Senior Engineer\r\n"
    );

    let parsed = parse_rfc5322_email(raw.as_bytes()).expect("valid RFC 5322 email");
    assert_eq!(parsed.message_id, "reply-999@mail.example.com");
    assert_eq!(
        parsed.in_reply_to.as_deref(),
        Some("compasify-issue-42-01J@compasify.local")
    );
    assert_eq!(
        parsed.references,
        vec![
            "root-1@compasify.local".to_owned(),
            "compasify-issue-42-01J@compasify.local".to_owned(),
        ]
    );
    assert_eq!(parsed.from_email, "nguyenvana@example.com");
    assert_eq!(parsed.from_name.as_deref(), Some("Nguyễn Văn A"));
    assert_eq!(
        parsed.to_addresses,
        vec![
            "support@compasify.local".to_owned(),
            "triage@compasify.local".to_owned()
        ]
    );
    assert_eq!(parsed.cc_addresses, vec!["dev@example.com".to_owned()]);
    assert_eq!(parsed.subject, "Re: [PROJ-42] Lỗi đăng nhập");
    assert_eq!(parsed.issue_key_hint.as_deref(), Some("PROJ-42"));
    assert_eq!(parsed.stripped_text_body, "We reproduced this on staging.");
    assert!(parsed.received_at_iso.starts_with("2026-12-10T21:18:11"));
}

#[test]
fn parses_nested_multipart_mime_with_qp_base64_and_attachments() {
    let png_bytes = b"\x89PNG\r\n\x1a\nMOCKPNGDATA";
    let png_b64 = STANDARD.encode(png_bytes);
    let html_b64 = STANDARD.encode("<p>Hello <b>Compasify</b> &amp; team</p>");

    let raw = format!(
        concat!(
            "Message-ID: <mime-001@example.com>\r\n",
            "From: \"Bob\" <bob@example.com>\r\n",
            "To: bugs@example.com\r\n",
            "Subject: [ENG-108] Crash report with screenshot\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/mixed; boundary=\"OUTER_BOUNDARY\"\r\n",
            "\r\n",
            "This is a multi-part message in MIME format.\r\n",
            "--OUTER_BOUNDARY\r\n",
            "Content-Type: multipart/alternative; boundary=\"INNER_ALT\"\r\n",
            "\r\n",
            "--INNER_ALT\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "Content-Transfer-Encoding: quoted-printable\r\n",
            "\r\n",
            "Line one with soft=\r\n",
            " wrap =3D ok!\r\n",
            "\r\n",
            "On Thu, Dec 10, 2026 at 9:00 PM Bob <bob@example.com> wrote:\r\n",
            "> Earlier quoted line\r\n",
            "--INNER_ALT\r\n",
            "Content-Type: text/html; charset=utf-8\r\n",
            "Content-Transfer-Encoding: base64\r\n",
            "\r\n",
            "{html_b64}\r\n",
            "--INNER_ALT--\r\n",
            "--OUTER_BOUNDARY\r\n",
            "Content-Type: image/png; name=\"screenshot.png\"\r\n",
            "Content-Disposition: attachment; filename=\"=?UTF-8?B?c2NyZWVuc2hvdC5wbmc=?=\"\r\n",
            "Content-Transfer-Encoding: base64\r\n",
            "\r\n",
            "{png_b64}\r\n",
            "--OUTER_BOUNDARY\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "Content-Disposition: inline; filename=\"stacktrace.txt\"\r\n",
            "Content-ID: <trace-1@example.com>\r\n",
            "\r\n",
            "panic at main.rs:42\r\n",
            "--OUTER_BOUNDARY--\r\n"
        ),
        html_b64 = html_b64,
        png_b64 = png_b64
    );

    let parsed = parse_rfc5322_email(raw.as_bytes()).expect("multipart MIME should parse");
    assert_eq!(parsed.issue_key_hint.as_deref(), Some("ENG-108"));
    assert_eq!(parsed.stripped_text_body, "Line one with soft wrap = ok!");
    assert_eq!(
        parsed.html_body.as_deref(),
        Some("<p>Hello <b>Compasify</b> &amp; team</p>")
    );
    assert_eq!(parsed.attachments.len(), 2);

    assert_eq!(parsed.attachments[0].filename, "screenshot.png");
    assert_eq!(parsed.attachments[0].content_type, "image/png");
    assert!(!parsed.attachments[0].is_inline);
    assert_eq!(parsed.attachments[0].bytes, png_bytes);

    assert_eq!(parsed.attachments[1].filename, "stacktrace.txt");
    assert!(parsed.attachments[1].is_inline);
    assert_eq!(parsed.attachments[1].content_id.as_deref(), Some("trace-1@example.com"));
    assert_eq!(parsed.attachments[1].bytes, b"panic at main.rs:42");
}

#[test]
fn rfc2047_and_subject_key_and_quote_stripping_edge_cases() {
    assert_eq!(
        decode_rfc2047("=?UTF-8?B?SGVsbG8=?=   =?UTF-8?Q?_World!?="),
        "Hello World!"
    );
    assert_eq!(
        decode_rfc2047("Prefix =?ISO-8859-1?Q?Caf=E9?= Suffix"),
        "Prefix Café Suffix"
    );

    assert_eq!(extract_subject_issue_key("[JC-1] Bug").as_deref(), Some("JC-1"));
    assert_eq!(
        extract_subject_issue_key("Re: [Compasify] [A1B-900] Deploy issue").as_deref(),
        Some("A1B-900")
    );
    assert_eq!(extract_subject_issue_key("[utf-8] Not an issue key"), None);
    assert_eq!(extract_subject_issue_key("ENG-42 without brackets"), None);

    let outlook_reply = "\
Approved for release.\r\n\
--- keep markdown divider ---\r\n\
\r\n\
-----Original Message-----\r\n\
From: Alice <alice@example.com>\r\n\
Sent: Thursday, December 10, 2026 9:00 PM\r\n\
To: Bob <bob@example.com>\r\n\
Subject: Re: [JC-1] Bug\r\n\
\r\n\
Old body";
    assert_eq!(
        strip_signatures_and_quotes(outlook_reply),
        "Approved for release.\n--- keep markdown divider ---"
    );
}

#[test]
fn normalizes_mailgun_sendgrid_postmark_generic_and_raw_eml_webhooks() {
    // 1. Mailgun form-urlencoded
    let mg_headers_json = r#"[["Message-Id","<mg-1@mailgun.org>"],["In-Reply-To","<orig-1@compasify.local>"]]"#;
    let mg_body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("sender", "reporter@acme.com")
        .append_pair("From", "Reporter <reporter@acme.com>")
        .append_pair("recipient", "inbox@compasify.local")
        .append_pair("Subject", "[OPS-55] Disk full on worker-01")
        .append_pair("body-plain", "Disk usage at 99%.\n\n-- \nSent from phone")
        .append_pair("stripped-text", "Disk usage at 99%.")
        .append_pair("timestamp", "1796937491")
        .append_pair("message-headers", mg_headers_json)
        .finish();
    let mg = parse_inbound_mail_webhook(
        &[(
            "Content-Type".to_owned(),
            "application/x-www-form-urlencoded".to_owned(),
        )],
        mg_body.as_bytes(),
    )
    .expect("Mailgun form webhook");
    assert_eq!(mg.message_id, "mg-1@mailgun.org");
    assert_eq!(mg.in_reply_to.as_deref(), Some("orig-1@compasify.local"));
    assert_eq!(mg.from_email, "reporter@acme.com");
    assert_eq!(mg.issue_key_hint.as_deref(), Some("OPS-55"));
    assert_eq!(mg.stripped_text_body, "Disk usage at 99%.");

    // 2. SendGrid form-urlencoded
    let sg_raw_headers = "Message-ID: <sg-77@sendgrid.net>\r\nIn-Reply-To: <orig-2@compasify.local>\r\nDate: Thu, 10 Dec 2026 21:00:00 +0000\r\n";
    let sg_body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("from", "\"Jane Doe\" <jane@acme.com>")
        .append_pair("to", "support@compasify.local")
        .append_pair("subject", "Cannot export CSV")
        .append_pair("text", "Export returns 500.\n> previous message")
        .append_pair("html", "<p>Export returns 500.</p>")
        .append_pair("headers", sg_raw_headers)
        .finish();
    let sg = parse_inbound_mail_webhook(
        &[(
            "Content-Type".to_owned(),
            "application/x-www-form-urlencoded".to_owned(),
        )],
        sg_body.as_bytes(),
    )
    .expect("SendGrid form webhook");
    assert_eq!(sg.message_id, "sg-77@sendgrid.net");
    assert_eq!(sg.in_reply_to.as_deref(), Some("orig-2@compasify.local"));
    assert_eq!(sg.from_email, "jane@acme.com");
    assert_eq!(sg.from_name.as_deref(), Some("Jane Doe"));
    assert_eq!(sg.stripped_text_body, "Export returns 500.");

    // 3. Postmark JSON
    let pm_json = serde_json::json!({
        "MessageID": "pm-88@postmarkapp.com",
        "FromFull": { "Email": "PM@Acme.com", "Name": "Product Manager" },
        "ToFull": [{ "Email": "help@compasify.local", "Name": "Help" }],
        "CcFull": [{ "Email": "lead@acme.com", "Name": "Lead" }],
        "Subject": "[UX-12] Dark mode contrast",
        "TextBody": "Please darken card borders.\n\n-- \nPM",
        "StrippedTextReply": "Please darken card borders.",
        "HtmlBody": "<p>Please darken card borders.</p>",
        "Date": "Thu, 10 Dec 2026 21:18:11 +0000",
        "Headers": [
            { "Name": "Message-ID", "Value": "<pm-header-88@postmarkapp.com>" },
            { "Name": "In-Reply-To", "Value": "<parent-12@compasify.local>" }
        ],
        "Attachments": [
            {
                "Name": "notes.txt",
                "Content": STANDARD.encode("contrast ratio 2.1"),
                "ContentType": "text/plain"
            }
        ]
    });
    let pm = parse_inbound_mail_webhook(
        &[("Content-Type".to_owned(), "application/json".to_owned())],
        serde_json::to_vec(&pm_json).unwrap().as_slice(),
    )
    .expect("Postmark JSON webhook");
    assert_eq!(pm.message_id, "pm-header-88@postmarkapp.com");
    assert_eq!(pm.in_reply_to.as_deref(), Some("parent-12@compasify.local"));
    assert_eq!(pm.from_email, "pm@acme.com");
    assert_eq!(pm.issue_key_hint.as_deref(), Some("UX-12"));
    assert_eq!(pm.attachments.len(), 1);
    assert_eq!(pm.attachments[0].bytes, b"contrast ratio 2.1");

    // 4. Generic JSON
    let gen_json = serde_json::json!({
        "message_id": "<gen-1@relay.local>",
        "from_email": "alerts@relay.local",
        "from_name": "Relay",
        "to_addresses": ["bugs@compasify.local"],
        "subject": "API latency spike",
        "text_body": "p99 > 2s"
    });
    let generic = parse_inbound_mail_webhook(
        &[("Content-Type".to_owned(), "application/json".to_owned())],
        serde_json::to_vec(&gen_json).unwrap().as_slice(),
    )
    .expect("Generic JSON webhook");
    assert_eq!(generic.message_id, "gen-1@relay.local");
    assert_eq!(generic.from_email, "alerts@relay.local");
    assert_eq!(generic.stripped_text_body, "p99 > 2s");

    // 5. Raw .eml
    let raw_eml =
        b"Message-ID: <eml-9@example.com>\r\nFrom: a@b.com\r\nTo: c@d.com\r\nSubject: Raw EML\r\n\r\nHello EML";
    let eml = parse_inbound_mail_webhook(&[("Content-Type".to_owned(), "message/rfc822".to_owned())], raw_eml)
        .expect("Raw .eml webhook");
    assert_eq!(eml.message_id, "eml-9@example.com");
    assert_eq!(eml.stripped_text_body, "Hello EML");

    // 6. Empty payload rejected
    assert!(matches!(
        parse_inbound_mail_webhook(&[], b""),
        Err(SdkError::InvalidConfig(_))
    ));
}
