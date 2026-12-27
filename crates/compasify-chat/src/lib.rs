//! Conversations between people of an organization: channels, direct messages and threads.
//!
//! External chat tools (Slack, Teams, Mattermost, Discord) are in `integration-chat`.

pub mod access;
pub mod body;
pub mod events;
pub mod host;
pub mod http;
pub mod models;
pub mod services;
