//! Offline demonstration of the outbound profile. The host, not the guest,
//! chooses the installation, resolves the approved destination and owns auth.
#![cfg(target_arch = "wasm32")]
#![no_std]

extern crate alloc;

#[path = "../src/guest/heap.rs"]
mod heap;

wit_bindgen::generate!({
    path: "../app-runtime-wasm/wit",
    world: "http-probe",
    generate_all,
});

use compasify::app::outbound::{self, ErrorCode, Method, Request};
use exports::compasify::app::status::Guest;
struct HttpProbe;
export!(HttpProbe);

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
