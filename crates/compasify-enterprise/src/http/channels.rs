//! Broadcast channels owned by this crate and who may listen to them.

use laravel::broadcast::Channels;
use laravel::prelude::*;

use crate::models::{ImportJob, ImportJobPolicy, User};

/// Live progress of imports.
pub fn channels(channel: &mut Channels) {
    channel.private("imports.{import_job}", import_private);
}

async fn import_private(import: ImportJob, user: Authenticated<User>) -> laravel::Result<bool> {
    user.can(ImportJobPolicy::view, &import).await
}
