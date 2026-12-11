pub mod imap;
pub mod mime;
pub mod plugin;
pub mod smart_links;
pub mod types;
pub mod webhook;

pub use imap::{ImapClient, build_imap_tls_config, ensure_rustls_ring_provider, validate_imap_host_and_resolve};
pub use mime::{
    decode_rfc2047, extract_message_id_list, extract_subject_issue_key, html_to_plain_text, normalize_message_id,
    parse_address_list, parse_email_date_to_iso, parse_rfc5322_email, parse_single_address,
    strip_signatures_and_quotes,
};
pub use plugin::MailIngestPlugin;
pub use smart_links::{classify_smart_link, extract_smart_link_metadata, resolve_smart_link};
pub use types::{
    ExtractedAttachment, ImapConfig, ImapConnectionReport, MailTlsMode, ParsedEmailDetail, SmartLinkKind,
    SmartLinkMetadata,
};
pub use webhook::parse_inbound_mail_webhook;
