use laravel::model::create;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::AuditLog;
use crate::support::provenance::{self, ActorType};

pub struct AuditLogger;

impl AuditLogger {
    #[allow(clippy::too_many_arguments)]
    pub async fn record(
        organization_id: u64,
        actor_id: Option<u64>,
        category: &str,
        action: &str,
        target_type: Option<&str>,
        target_id: Option<u64>,
        summary: impl Into<String>,
        diff: Value,
        ip_address: Option<&str>,
    ) -> laravel::Result<AuditLog> {
        let actor_type = provenance::current_actor_type();
        let correlation_id = provenance::current_correlation_id();
        Self::record_with_provenance(
            organization_id,
            actor_id,
            actor_type,
            correlation_id.as_deref(),
            category,
            action,
            target_type,
            target_id,
            summary,
            diff,
            ip_address,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn record_with_provenance(
        organization_id: u64,
        actor_id: Option<u64>,
        actor_type: ActorType,
        correlation_id: Option<&str>,
        category: &str,
        action: &str,
        target_type: Option<&str>,
        target_id: Option<u64>,
        summary: impl Into<String>,
        diff: Value,
        ip_address: Option<&str>,
    ) -> laravel::Result<AuditLog> {
        let summary_str = summary.into();
        let truncated: String = summary_str.chars().take(480).collect();

        create!(AuditLog {
            organization_id,
            actor_id,
            actor_type,
            correlation_id,
            category,
            action,
            target_type,
            target_id: target_id.map(|id| id as i64),
            summary: &truncated,
            diff: if diff.is_null() { json!({}) } else { diff },
            ip_address,
            created_at: laravel::now(),
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn record_from_request(
        request: &Request,
        organization_id: u64,
        actor_id: u64,
        category: &str,
        action: &str,
        target_type: Option<&str>,
        target_id: Option<u64>,
        summary: impl Into<String>,
        diff: Value,
    ) -> laravel::Result<AuditLog> {
        let ip = request.ip().to_string();
        Self::record(
            organization_id,
            Some(actor_id),
            category,
            action,
            target_type,
            target_id,
            summary,
            diff,
            Some(ip.as_str()),
        )
        .await
    }
}
