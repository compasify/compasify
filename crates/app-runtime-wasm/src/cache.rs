//! Bounded per-node compilation cache. Never trust a digest stored beside a
//! native image: only an image produced by THIS process's Engine is reusable.
//! On a cold restart the first verified call recompiles from signed Wasm.
use crate::{Fault, engine::Prepared};
use cap_std::{
    ambient_authority,
    fs::{Dir, OpenOptions},
};
use integration_sdk::app_package::digest;
use std::{
    collections::VecDeque,
    io::{Read, Write},
    sync::{LazyLock, Mutex},
};
use wasmtime::{Engine, component::Component};

const ENGINE_VERSION: &str = "wasmtime-48.0.11-v1";
const ENTRY: &str = "component.cwasm";
const HOT: usize = 3;
const SLOTS: usize = 8;
const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
struct Cache {
    hot: VecDeque<(String, Prepared)>,
    // SHA-256 of the exact Wasmtime-generated native image, held in private
    // process memory only. Losing this proof is always a cache miss.
    proofs: VecDeque<(String, String)>,
}
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

pub(crate) fn hit(key: &str) -> Option<Prepared> {
    CACHE
        .lock()
        .ok()?
        .hot
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
}

fn directory(key: &str) -> Option<Dir> {
    if !integration_sdk::app_manifest::valid_digest(key) {
        return None;
    }
    let mut root = Dir::open_ambient_dir(".", ambient_authority()).ok()?;
    #[cfg(test)]
    let segments = &["target", "unit-cache", "app-cache"];
    #[cfg(not(test))]
    let segments = &["storage", "app", "app-cache"];
    for name in segments {
        if !root.exists(name) {
            root.create_dir(name).ok()?;
        }
        if !root.symlink_metadata(name).ok()?.is_dir() {
            return None;
        }
        root = root.open_dir(name).ok()?;
    }
    // A full or unavailable cache is not grounds to delete unrelated data.
    if !root.exists(key) {
        if root.entries().ok()?.take(SLOTS).count() >= SLOTS {
            return None;
        }
        root.create_dir(key).ok()?;
    }
    if !root.symlink_metadata(key).ok()?.is_dir() {
        return None;
    }
    let folder = root.open_dir(key).ok()?;
    if !folder.exists(ENGINE_VERSION) {
        folder.create_dir(ENGINE_VERSION).ok()?;
    }
    if !folder.symlink_metadata(ENGINE_VERSION).ok()?.is_dir() {
        return None;
    }
    folder.open_dir(ENGINE_VERSION).ok()
}

pub(crate) fn restore(key: &str, engine: &Engine) -> Option<Component> {
    let expected = CACHE.lock().ok()?.proofs.iter().find(|(k, _)| k == key)?.1.clone();
    let dir = directory(key)?;
    let meta = dir.symlink_metadata(ENTRY).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
        return None;
    }
    let mut buf = Vec::new();
    dir.open(ENTRY)
        .ok()?
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() > MAX_BYTES || digest(&buf) != expected {
        return None;
    }
    // SAFETY: expected is installed exclusively by remember() from serialize()
    // on our own singleton Engine for the verified source digest. We check
    // the complete private buffer and never deserialize a mapped file.
    unsafe { Component::deserialize(engine, &buf) }.ok()
}

pub(crate) fn remember(key: String, component: &Component, prepared: &Prepared) -> Result<(), Fault> {
    let image = component.serialize().map_err(|_| Fault::Internal)?;
    if image.len() > MAX_BYTES {
        return Err(Fault::Limit);
    }
    if let Some(dir) = directory(&key) {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        if let Ok(mut file) = dir.open_with(ENTRY, &opts) {
            // A short write cannot authenticate on read.
            let _ = file.write_all(&image);
        }
    }
    let mut cache = CACHE.lock().map_err(|_| Fault::Internal)?;
    cache.proofs.retain(|(k, _)| k != &key);
    cache.proofs.push_front((key.clone(), digest(&image)));
    cache.proofs.truncate(SLOTS);
    cache.hot.push_front((key, prepared.clone()));
    cache.hot.truncate(HOT);
    Ok(())
}
