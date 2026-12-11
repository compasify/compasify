use integration_confluence::{confluence_storage_to_doc, markdown_to_confluence_storage, storage_to_tiptap};

#[test]
fn converts_rich_storage_xhtml_to_tiptap_html_markdown_and_plain_text() {
    let storage = r#"
<h1>Architecture &amp; Design &mdash; Overview</h1>
<p>This&nbsp;page describes <strong>core</strong> <em>service</em> <del>legacy</del> <code>v2</code> and <a href="https://jira.example.com/browse/ENG-42">ENG-42</a>.<br>Second line &rsquo;quoted&rsquo; for R&D.</p>
<hr>
<blockquote><p>Keep services stateless.</p></blockquote>
<ul>
  <li>First bullet</li>
  <li>Second bullet<ul><li>Nested item</li></ul></li>
</ul>
<ol>
  <li>Step one</li>
  <li>Step two</li>
</ol>
<ac:task-list>
  <ac:task>
    <ac:task-status>complete</ac:task-status>
    <ac:task-body>Provision database</ac:task-body>
  </ac:task>
  <ac:task>
    <ac:task-status>incomplete</ac:task-status>
    <ac:task-body>Enable TLS</ac:task-body>
  </ac:task>
</ac:task-list>
<table>
  <thead><tr><th>Service</th><th>Port</th></tr></thead>
  <tbody><tr><td>API</td><td>8080</td></tr></tbody>
</table>
<ac:structured-macro ac:name="code">
  <ac:parameter ac:name="language">rust</ac:parameter>
  <ac:plain-text-body><![CDATA[fn main() {
    println!("hello");
}]]></ac:plain-text-body>
</ac:structured-macro>
<ac:structured-macro ac:name="warning">
  <ac:parameter ac:name="title">Rollout Note</ac:parameter>
  <ac:rich-text-body><p>Deploy during maintenance window.</p></ac:rich-text-body>
</ac:structured-macro>
<p><ac:image ac:alt="System Diagram"><ri:attachment ri:filename="arch diagram.png" /></ac:image></p>
<p><ac:image ac:alt="External Logo"><ri:url ri:value="https://cdn.example.com/logo.png" /></ac:image></p>
<p><img src="/download/thumbnails/100/thumb.jpg" alt="Thumb"></p>
"#;

    let doc = confluence_storage_to_doc("Architecture", storage, "https://confluence.example.com/");
    assert_eq!(doc.title, "Architecture");

    // TipTap JSON checks
    assert_eq!(doc.tiptap_json["type"], "doc");
    let content = doc.tiptap_json["content"].as_array().expect("tiptap content array");
    assert!(
        content
            .iter()
            .any(|n| n["type"] == "heading" && n["attrs"]["level"] == 1)
    );
    assert!(content.iter().any(|n| n["type"] == "horizontalRule"));
    assert!(content.iter().any(|n| n["type"] == "bulletList"));
    assert!(content.iter().any(|n| n["type"] == "orderedList"));
    assert!(content.iter().any(|n| n["type"] == "taskList"));
    assert!(content.iter().any(|n| n["type"] == "table"));
    assert!(
        content
            .iter()
            .any(|n| n["type"] == "codeBlock" && n["attrs"]["language"] == "rust")
    );

    // Check taskList items
    let task_list = content.iter().find(|n| n["type"] == "taskList").unwrap();
    let tasks = task_list["content"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0]["attrs"]["checked"], true);
    assert_eq!(tasks[1]["attrs"]["checked"], false);

    // Check TipTap helper matches
    assert_eq!(
        storage_to_tiptap(storage, "https://confluence.example.com/"),
        doc.tiptap_json
    );

    // Clean HTML checks
    assert!(doc.clean_html.contains("<h1>Architecture &amp; Design — Overview</h1>"));
    assert!(doc.clean_html.contains("<strong>core</strong>"));
    assert!(doc.clean_html.contains("<em>service</em>"));
    assert!(doc.clean_html.contains("<s>legacy</s>"));
    assert!(doc.clean_html.contains("<code>v2</code>"));
    assert!(
        doc.clean_html
            .contains(r#"href="https://jira.example.com/browse/ENG-42""#)
    );
    assert!(doc.clean_html.contains(r#"class="language-rust""#));
    assert!(doc.clean_html.contains(r#"confluence-panel-warning"#));

    // Markdown checks
    assert!(doc.markdown.contains("# Architecture & Design — Overview"));
    assert!(doc.markdown.contains("**core**"));
    assert!(doc.markdown.contains("- First bullet"));
    assert!(doc.markdown.contains("1. Step one"));
    assert!(doc.markdown.contains("- [x] Provision database"));
    assert!(doc.markdown.contains("- [ ] Enable TLS"));
    assert!(doc.markdown.contains("| Service | Port |"));
    assert!(
        doc.markdown
            .contains("```rust\nfn main() {\n    println!(\"hello\");\n}\n```")
    );
    assert!(doc.markdown.contains("> **[WARNING]** Rollout Note"));

    // Plain text checks
    assert!(doc.plain_text.contains("Architecture & Design — Overview"));
    assert!(doc.plain_text.contains("Second line ’quoted’ for R&D."));
    assert!(doc.plain_text.contains("[WARNING] Rollout Note"));
    assert!(doc.plain_text.contains("Deploy during maintenance window."));

    // Image refs checks
    assert_eq!(doc.image_refs.len(), 3);
    assert_eq!(doc.image_refs[0].filename.as_deref(), Some("arch diagram.png"));
    assert!(doc.image_refs[0].is_attachment);
    assert_eq!(
        doc.image_refs[0].src,
        "https://confluence.example.com/download/attachments/arch+diagram.png"
    );
    assert_eq!(doc.image_refs[1].src, "https://cdn.example.com/logo.png");
    assert!(!doc.image_refs[1].is_attachment);
    assert_eq!(
        doc.image_refs[2].src,
        "https://confluence.example.com/download/thumbnails/100/thumb.jpg"
    );
}

#[test]
fn sanitizes_xss_and_handles_panels_and_markdown_roundtrip() {
    let hostile = r#"
<script>alert('xss')</script>
<p><a href="javascript:alert(1)">Click</a> and <a href="https://safe.example.com">Safe</a></p>
<ac:structured-macro ac:name="info"><ac:rich-text-body><p>Info &hellip;</p></ac:rich-text-body></ac:structured-macro>
<ac:structured-macro ac:name="note"><ac:rich-text-body><p>Note here</p></ac:rich-text-body></ac:structured-macro>
<ac:structured-macro ac:name="tip"><ac:rich-text-body><p>Tip here</p></ac:rich-text-body></ac:structured-macro>
"#;
    let doc = confluence_storage_to_doc("Safe", hostile, "https://wiki.example.com");
    assert!(!doc.clean_html.contains("<script"));
    assert!(!doc.clean_html.contains("alert('xss')"));
    assert!(!doc.clean_html.contains("javascript:"));
    assert!(doc.clean_html.contains(r#"href="https://safe.example.com""#));
    assert!(doc.markdown.contains("> **[INFO]**"));
    assert!(doc.markdown.contains("> **[NOTE]**"));
    assert!(doc.markdown.contains("> **[TIP]**"));

    let md = "# Sprint 12 Retro\n\nSummary with **bold**, *italic*, `inline`, and [Jira](https://jira.example.com).\n\n- Item A\n- Item B\n\n```json\n{\"ok\": true}\n```\n";
    let storage = markdown_to_confluence_storage(md);
    assert!(storage.contains("<h1>Sprint 12 Retro</h1>"));
    assert!(storage.contains("<strong>bold</strong>"));
    assert!(storage.contains("<em>italic</em>"));
    assert!(storage.contains("<code>inline</code>"));
    assert!(storage.contains(r#"<a href="https://jira.example.com">Jira</a>"#));
    assert!(storage.contains("<ul><li>Item A</li><li>Item B</li></ul>"));
    assert!(storage.contains(r#"<ac:structured-macro ac:name="code">"#));
    assert!(storage.contains(r#"<ac:parameter ac:name="language">json</ac:parameter>"#));

    let roundtrip = confluence_storage_to_doc("Sprint 12 Retro", &storage, "https://wiki.example.com");
    assert!(roundtrip.plain_text.contains("Sprint 12 Retro"));
    assert!(roundtrip.plain_text.contains("Item A"));
    assert!(roundtrip.plain_text.contains("{\"ok\": true}"));
}

#[test]
fn blocks_control_char_obfuscated_schemes_and_svg_data_urls() {
    let xhtml = concat!(
        r#"<p><a href="java&#x09;script:alert(1)">TabJS</a>"#,
        r#" <a href="&#x00;javascript:alert(2)">NullJS</a>"#,
        r#" <a href="vb&#x0a;script:msgbox(1)">NlVbs</a>"#,
        r#" <a href="data:&#x09;text/html,&lt;script&gt;alert(3)&lt;/script&gt;">DataHtml</a>"#,
        r#" <a href="data:image/svg+xml;base64,PHN2ZyBvbmxvYWQ9YWxlcnQoMSk+">DataSvgLink</a>"#,
        r#" <a href="https://safe.example.com/ok">SafeLink</a></p>"#,
        r#"<p><img src="data:image/svg+xml,&lt;svg onload=alert(4)&gt;" alt="bad" />"#,
        r#"<img src="data:image/png;base64,iVBORw0KGgo=" alt="okpng" /></p>"#,
    );

    let doc = confluence_storage_to_doc("Security", xhtml, "https://wiki.example.com");
    assert!(!doc.clean_html.contains("javascript:"));
    assert!(!doc.clean_html.contains("vbscript:"));
    assert!(!doc.clean_html.contains("data:text/html"));
    assert!(!doc.clean_html.contains("data:image/svg+xml"));
    assert!(!doc.clean_html.contains("alert("));
    assert!(!doc.clean_html.contains("msgbox("));
    assert!(doc.clean_html.contains(r#"href="https://safe.example.com/ok""#));
    assert!(doc.clean_html.contains(r#"src="data:image/png;base64,iVBORw0KGgo=""#));
    assert_eq!(doc.image_refs.len(), 1);
    assert_eq!(doc.image_refs[0].alt.as_deref(), Some("okpng"));

    // Markdown -> storage link sanitization with control-char obfuscation and SVG data URL
    let md = "[x](java\tscript:alert(1)) [y](j\x00avascript:alert(2)) [z](data:image/svg+xml,<svg/>) [ok](https://example.org/doc)";
    let storage = markdown_to_confluence_storage(md);
    assert!(!storage.contains("javascript:"));
    assert!(!storage.contains("data:image/svg+xml"));
    assert!(storage.contains(r#"<a href="https://example.org/doc">ok</a>"#));
}
