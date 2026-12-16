use std::io::{Cursor, Read};

use laravel::db;
use laravel::time::Timestamp;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};

use crate::models::{AssetExtractionStatus, PageAsset};
use crate::services::file_storage::{self, imported};

pub const MAX_PDF_BYTES: usize = 50 * 1024 * 1024;
pub const MAX_PDF_PAGES: usize = 500;
pub const MAX_EXTRACTED_CHARS: usize = 500_000;
pub const MAX_XML_DEPTH: usize = 64;
pub const MAX_XML_NODES: usize = 100_000;
pub const MAX_UNCOMPRESSED_BYTES: usize = 50 * 1024 * 1024;
const MAX_ZIP_COMPRESSION_RATIO: u64 = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtractionOutcome {
    Completed(String),
    Unsupported,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AssetTextKind {
    Pdf,
    Docx,
    PlainText,
    Unsupported,
}

fn detect_kind(filename: &str, mime_type: &str) -> AssetTextKind {
    let ext = filename
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(filename)
        .rsplit_once('.')
        .map(|(_, e)| e.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let mime = mime_type.trim().to_ascii_lowercase();

    if ext == "pdf" || mime == "application/pdf" {
        return AssetTextKind::Pdf;
    }
    if ext == "docx" || mime == "application/vnd.openxmlformats-officedocument.wordprocessingml.document" {
        return AssetTextKind::Docx;
    }
    if matches!(ext.as_str(), "md" | "markdown" | "txt" | "csv" | "json")
        || matches!(
            mime.as_str(),
            "text/plain" | "text/markdown" | "text/csv" | "application/json"
        )
    {
        return AssetTextKind::PlainText;
    }

    AssetTextKind::Unsupported
}

pub async fn extract_text_for_bytes(filename: &str, mime_type: &str, bytes: Vec<u8>) -> ExtractionOutcome {
    match detect_kind(filename, mime_type) {
        AssetTextKind::Unsupported => ExtractionOutcome::Unsupported,
        AssetTextKind::PlainText => extract_plain_text(&bytes),
        AssetTextKind::Docx => extract_docx_text(&bytes),
        AssetTextKind::Pdf => {
            if bytes.len() > MAX_PDF_BYTES {
                return ExtractionOutcome::Failed(format!(
                    "PDF exceeds maximum extraction size of {MAX_PDF_BYTES} bytes."
                ));
            }
            match tokio::task::spawn_blocking(move || extract_pdf_text(&bytes)).await {
                Ok(outcome) => outcome,
                Err(err) => ExtractionOutcome::Failed(format!("PDF extraction task failed: {err}")),
            }
        }
    }
}

pub async fn extract_and_store_for_asset(asset: &PageAsset) -> laravel::Result<AssetExtractionStatus> {
    let kind = detect_kind(&asset.filename, &asset.mime_type);
    if kind == AssetTextKind::Unsupported {
        upsert_search_text(asset, "", AssetExtractionStatus::Unsupported, None).await?;
        return Ok(AssetExtractionStatus::Unsupported);
    }

    if asset.size_bytes < 0 || asset.size_bytes as usize > MAX_PDF_BYTES {
        let msg = format!("Asset exceeds maximum extraction size of {MAX_PDF_BYTES} bytes.");
        upsert_search_text(asset, "", AssetExtractionStatus::Failed, Some(&msg)).await?;
        return Ok(AssetExtractionStatus::Failed);
    }

    let bytes_result: laravel::Result<Vec<u8>> = if asset.storage_disk == imported::DISK {
        imported::page_bytes(asset).await
    } else {
        let disk = file_storage::disk_for_stored(&asset.storage_disk).await?;
        disk.get_with_limit(&asset.storage_path, MAX_PDF_BYTES as u64)
            .await
            .map(|b| b.to_vec())
    };

    let bytes = match bytes_result {
        Ok(b) => b,
        Err(err) => {
            let msg = format!("Failed to read asset bytes: {err}");
            upsert_search_text(asset, "", AssetExtractionStatus::Failed, Some(&msg)).await?;
            return Ok(AssetExtractionStatus::Failed);
        }
    };

    let outcome = extract_text_for_bytes(&asset.filename, &asset.mime_type, bytes).await;
    match outcome {
        ExtractionOutcome::Completed(text) => {
            upsert_search_text(asset, &text, AssetExtractionStatus::Completed, None).await?;
            Ok(AssetExtractionStatus::Completed)
        }
        ExtractionOutcome::Unsupported => {
            upsert_search_text(asset, "", AssetExtractionStatus::Unsupported, None).await?;
            Ok(AssetExtractionStatus::Unsupported)
        }
        ExtractionOutcome::Failed(err) => {
            upsert_search_text(asset, "", AssetExtractionStatus::Failed, Some(&err)).await?;
            Ok(AssetExtractionStatus::Failed)
        }
    }
}

pub async fn extract_and_store_by_asset_id(page_asset_id: u64) -> laravel::Result<Option<AssetExtractionStatus>> {
    let Some(asset) = PageAsset::find(page_asset_id).await? else {
        return Ok(None);
    };
    let status = extract_and_store_for_asset(&asset).await?;
    Ok(Some(status))
}

async fn upsert_search_text(
    asset: &PageAsset,
    extracted_text: &str,
    status: AssetExtractionStatus,
    error_message: Option<&str>,
) -> laravel::Result<()> {
    let oid = asset.organization_id as i64;
    let pid = asset.page_id as i64;
    let aid = asset.id as i64;
    let status_str = status.as_str();
    let now: Timestamp = laravel::now().into();
    let extracted_at = (status == AssetExtractionStatus::Completed).then_some(now);
    let err_trimmed = error_message.map(|m| truncate_chars(m, 2000));
    let err_opt = err_trimmed.as_deref();

    db::query!(
        "INSERT INTO page_asset_search_texts
            (organization_id, page_id, page_asset_id, extracted_text, extraction_status, error_message, extracted_at, created_at, updated_at)
         VALUES ({oid}, {pid}, {aid}, {extracted_text}, {status_str}, {err_opt}::text, {extracted_at}::timestamptz, {now}, {now})
         ON CONFLICT (page_asset_id) DO UPDATE SET
            organization_id = EXCLUDED.organization_id,
            page_id = EXCLUDED.page_id,
            extracted_text = EXCLUDED.extracted_text,
            extraction_status = EXCLUDED.extraction_status,
            error_message = EXCLUDED.error_message,
            extracted_at = EXCLUDED.extracted_at,
            updated_at = EXCLUDED.updated_at"
    )
    .insert()
    .await?;

    Ok(())
}

fn extract_plain_text(bytes: &[u8]) -> ExtractionOutcome {
    if bytes.len() > MAX_UNCOMPRESSED_BYTES {
        return ExtractionOutcome::Failed(format!(
            "Text asset exceeds maximum size of {MAX_UNCOMPRESSED_BYTES} bytes."
        ));
    }
    let decoded = String::from_utf8_lossy(bytes);
    let stripped = decoded.strip_prefix('\u{FEFF}').unwrap_or(&decoded);
    ExtractionOutcome::Completed(truncate_chars(stripped.trim(), MAX_EXTRACTED_CHARS))
}

fn extract_pdf_text(bytes: &[u8]) -> ExtractionOutcome {
    if bytes.len() > MAX_PDF_BYTES {
        return ExtractionOutcome::Failed(format!("PDF exceeds maximum extraction size of {MAX_PDF_BYTES} bytes."));
    }
    let doc = match lopdf::Document::load_mem(bytes) {
        Ok(d) => d,
        Err(err) => return ExtractionOutcome::Failed(format!("Invalid or unreadable PDF: {err}")),
    };

    let page_nums: Vec<u32> = doc.get_pages().keys().copied().take(MAX_PDF_PAGES).collect();
    if page_nums.is_empty() {
        return ExtractionOutcome::Completed(String::new());
    }

    let mut out = String::new();
    let mut char_count = 0usize;
    let mut had_any_success = false;
    let mut last_error: Option<String> = None;

    for page_num in page_nums {
        match doc.extract_text(&[page_num]) {
            Ok(page_text) => {
                had_any_success = true;
                let trimmed = page_text.trim();
                if !trimmed.is_empty() {
                    if !out.is_empty() {
                        out.push('\n');
                        char_count += 1;
                    }
                    let remaining = MAX_EXTRACTED_CHARS.saturating_sub(char_count);
                    if remaining == 0 {
                        break;
                    }
                    let slice = truncate_chars(trimmed, remaining);
                    char_count += slice.chars().count();
                    out.push_str(&slice);
                    if char_count >= MAX_EXTRACTED_CHARS {
                        break;
                    }
                }
            }
            Err(err) => {
                last_error = Some(err.to_string());
            }
        }
    }

    if !had_any_success && let Some(err) = last_error {
        return ExtractionOutcome::Failed(format!("Failed to extract PDF text: {err}"));
    }

    ExtractionOutcome::Completed(out)
}

fn extract_docx_text(bytes: &[u8]) -> ExtractionOutcome {
    if bytes.len() > MAX_UNCOMPRESSED_BYTES {
        return ExtractionOutcome::Failed(format!(
            "DOCX exceeds maximum extraction size of {MAX_UNCOMPRESSED_BYTES} bytes."
        ));
    }
    let mut archive = match zip::ZipArchive::new(Cursor::new(bytes)) {
        Ok(a) => a,
        Err(err) => return ExtractionOutcome::Failed(format!("Invalid DOCX archive: {err}")),
    };

    let mut file = match archive.by_name("word/document.xml") {
        Ok(f) => f,
        Err(err) => return ExtractionOutcome::Failed(format!("Missing word/document.xml: {err}")),
    };

    let declared = file.size();
    if declared > MAX_UNCOMPRESSED_BYTES as u64 {
        return ExtractionOutcome::Failed("DOCX word/document.xml exceeds uncompressed size limit.".to_owned());
    }
    let compressed = file.compressed_size();
    if file.compression() != zip::CompressionMethod::Stored
        && ((compressed == 0 && declared > 0) || declared > compressed.saturating_mul(MAX_ZIP_COMPRESSION_RATIO))
    {
        return ExtractionOutcome::Failed("DOCX archive exceeds safe compression ratio.".to_owned());
    }

    let mut xml_bytes = Vec::with_capacity((declared as usize).min(64 * 1024));
    let mut chunk = [0_u8; 8192];
    loop {
        let n = match file.read(&mut chunk) {
            Ok(n) => n,
            Err(err) => return ExtractionOutcome::Failed(format!("Failed reading DOCX XML: {err}")),
        };
        if n == 0 {
            break;
        }
        if xml_bytes.len() + n > MAX_UNCOMPRESSED_BYTES {
            return ExtractionOutcome::Failed("DOCX word/document.xml exceeds uncompressed size limit.".to_owned());
        }
        xml_bytes.extend_from_slice(&chunk[..n]);
    }

    if file.compression() != zip::CompressionMethod::Stored
        && ((compressed == 0 && !xml_bytes.is_empty())
            || (xml_bytes.len() as u64) > compressed.saturating_mul(MAX_ZIP_COMPRESSION_RATIO))
    {
        return ExtractionOutcome::Failed("DOCX archive exceeds safe compression ratio.".to_owned());
    }

    let xml = String::from_utf8_lossy(&xml_bytes);
    parse_docx_document_text(&xml)
}

fn parse_docx_document_text(xml: &str) -> ExtractionOutcome {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut nodes: usize = 0;
    let mut in_text = false;
    let mut out = String::new();
    let mut char_count = 0usize;

    let push_char = |ch: char, out: &mut String, count: &mut usize| -> bool {
        if *count >= MAX_EXTRACTED_CHARS {
            return false;
        }
        out.push(ch);
        *count += 1;
        true
    };

    let push_str = |s: &str, out: &mut String, count: &mut usize| -> bool {
        if *count >= MAX_EXTRACTED_CHARS {
            return false;
        }
        let remaining = MAX_EXTRACTED_CHARS - *count;
        let clipped = truncate_chars(s, remaining);
        *count += clipped.chars().count();
        out.push_str(&clipped);
        *count < MAX_EXTRACTED_CHARS
    };

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                nodes += 1;
                if depth > MAX_XML_DEPTH || nodes > MAX_XML_NODES {
                    return ExtractionOutcome::Failed(
                        "DOCX word/document.xml exceeds XML depth or node limits.".to_owned(),
                    );
                }
                if e.local_name().as_ref() == "t" {
                    in_text = true;
                }
            }
            Ok(Event::Empty(e)) => {
                nodes += 1;
                if nodes > MAX_XML_NODES {
                    return ExtractionOutcome::Failed("DOCX word/document.xml exceeds XML node limits.".to_owned());
                }
                match e.local_name().as_ref() {
                    "tab" => {
                        if !push_char('\t', &mut out, &mut char_count) {
                            break;
                        }
                    }
                    "br" | "cr" => {
                        if !push_char('\n', &mut out, &mut char_count) {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if in_text
                    && !push_str(
                        e.xml_content(XmlVersion::Implicit1_0).as_ref(),
                        &mut out,
                        &mut char_count,
                    )
                {
                    break;
                }
            }
            Ok(Event::CData(e)) => {
                if in_text && !push_str(e.as_ref(), &mut out, &mut char_count) {
                    break;
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if in_text {
                    if let Ok(Some(ch)) = e.resolve_char_ref() {
                        if !push_char(ch, &mut out, &mut char_count) {
                            break;
                        }
                    } else if let Some(rep) = resolve_predefined_entity(e.as_ref()) {
                        if !push_str(rep, &mut out, &mut char_count) {
                            break;
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                match e.local_name().as_ref() {
                    "t" => in_text = false,
                    "p" | "tr" => {
                        if !out.is_empty() && !out.ends_with('\n') && !push_char('\n', &mut out, &mut char_count) {
                            break;
                        }
                    }
                    "tc" => {
                        if !out.is_empty()
                            && !out.ends_with(['\n', '\t', ' '])
                            && !push_char(' ', &mut out, &mut char_count)
                        {
                            break;
                        }
                    }
                    _ => {}
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) => break,
            Err(err) => return ExtractionOutcome::Failed(format!("Malformed DOCX XML: {err}")),
            _ => {}
        }
    }

    ExtractionOutcome::Completed(out.trim().to_owned())
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_owned();
    }
    s.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    #[test]
    fn extracts_plain_text_formats() {
        let md = b"\xEF\xBB\xBF# Ki\xE1\xBA\xBFn tr\xC3\xBAc\nCh\xE1\xBB\xA9ng ch\xE1\xBB\x89 ISO 27001";
        let res = extract_plain_text(md);
        assert_eq!(
            res,
            ExtractionOutcome::Completed("# Kiến trúc\nChứng chỉ ISO 27001".to_owned())
        );
    }

    #[test]
    fn extracts_docx_text_nodes_with_tables_and_breaks() {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("[Content_Types].xml", opts).unwrap();
            zip.write_all(b"<Types/>").unwrap();
            zip.start_file("word/document.xml", opts).unwrap();
            zip.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
                <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
                  <w:body>
                    <w:p><w:r><w:t>Hello</w:t><w:tab/><w:t>World &amp; Docs</w:t><w:br/><w:t>Line 2</w:t></w:r></w:p>
                    <w:p><w:r><w:t>ISO 27001</w:t></w:r></w:p>
                  </w:body>
                </w:document>"#,
            )
            .unwrap();
            zip.finish().unwrap();
        }
        let outcome = extract_docx_text(cursor.get_ref());
        assert_eq!(
            outcome,
            ExtractionOutcome::Completed("Hello\tWorld & Docs\nLine 2\nISO 27001".to_owned())
        );
    }

    #[test]
    fn enforces_xml_depth_limit_on_docx() {
        let mut xml = String::from("<w:document>");
        for _ in 0..70 {
            xml.push_str("<w:x>");
        }
        for _ in 0..70 {
            xml.push_str("</w:x>");
        }
        xml.push_str("</w:document>");
        assert!(matches!(parse_docx_document_text(&xml), ExtractionOutcome::Failed(_)));
    }

    #[test]
    fn extracts_pdf_text_with_lopdf() {
        use lopdf::content::{Content, Operation};
        use lopdf::{Document, Object, Stream, dictionary};

        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! {
                "F1" => font_id,
            },
        });
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![50.into(), 700.into()]),
                Operation::new("Tj", vec![Object::string_literal("ISO 27001 Compliance")]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page_id.into()],
                "Count" => 1,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);

        let mut buf = Vec::new();
        doc.save_to(&mut buf).unwrap();

        let outcome = extract_pdf_text(&buf);
        match outcome {
            ExtractionOutcome::Completed(text) => assert!(text.contains("ISO 27001 Compliance"), "got: {text:?}"),
            other => panic!("unexpected outcome: {other:?}"),
        }
    }
}
