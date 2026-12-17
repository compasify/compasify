#![allow(clippy::collapsible_if, clippy::large_enum_variant, clippy::obfuscated_if_else)]

pub mod actions;
pub mod console;
pub mod events;
pub mod host;
pub mod http;
pub mod jobs;
pub mod listeners;
pub mod mail;
pub mod models;
pub mod services;
pub mod workflows;

pub use compasify_core::support;
pub use host::{AutomationHost, register as register_host};
