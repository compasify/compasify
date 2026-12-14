//! Offline demonstration of the outbound profile. The host, not the guest,
//! chooses the installation, resolves the approved destination and owns auth.
#![cfg(target_arch = "wasm32")]
#![no_std]

extern crate alloc;

use compasify_app_sdk::http_wit::{self as bindings, compasify, exports};

use compasify::app::outbound::{self, ErrorCode, Method, Request};
use exports::compasify::app::status::Guest;
struct HttpProbe;
bindings::export!(HttpProbe with_types_in bindings);

impl Guest for HttpProbe {
    fn probe() -> Result<u16, ErrorCode> {
        outbound::send(&Request {
            destination: 0,
            verb: Method::Get,
            path: "/status".into(),
            secret_ref: Some("token".into()),
            body: alloc::vec::Vec::new(),
        })
    }
}
