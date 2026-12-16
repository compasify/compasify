// Wasmtime's typed Component linkers add a nested Send/Sync proof to
// package commands. This is a compile-time trait bound, not a runtime limit.
#![cfg_attr(feature = "wasm-apps", recursion_limit = "256")]

pub mod actions;
mod app;
pub mod bridges;
pub mod config;
pub mod console;
pub mod events;
pub mod http;
pub mod jobs;
pub mod listeners;
pub mod mail;
pub mod models;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod services;
pub mod support;
pub mod testing;
pub mod workflows;

pub use app::{configure, create};
