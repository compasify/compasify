//! Static adapter table: generated paths only. This is not a trust database.
pub struct Registration {
    pub id: &'static str,
    pub manifest: &'static str,
    pub digest: &'static str,
    pub panel_digest: &'static str,
    pub panel: Option<&'static [u8]>,
    pub migrations: &'static [&'static [u8]],
    pub invoke: compasify_app_sdk::native::Invoke,
}

include!("generated.rs");
