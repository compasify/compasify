use laravel::broadcast;
use laravel::model::update;
use laravel::prelude::*;
use laravel::queue::{Queueable, job};
use serde_json::{Value, json};

use crate::actions::importer::apply_archive;
use crate::http::handlers::importer::MAX_IMPORT_PAYLOAD_BYTES;
use crate::models::{ImportJob, ImportJobStatus, ImportSourceType};
use crate::services::file_storage;

#[derive(Clone, Debug, Queueable)]
pub struct ImportJiraArchive {
    pub import_job_id: u64,
    pub revision: Option<i64>,
}

#[job(tries = 1, timeout = 300.seconds())]
impl ImportJiraArchive {
    pub async fn handle(self) -> laravel::Result<()> {
        let mut job = ImportJob::find_or_fail(self.import_job_id).await?;
        let now = laravel::now();
        update!(job {
            status: ImportJobStatus::Running,
            progress_percent: 5,
            started_at: Some(now),
        })
        .await?;

        let res = async {
            let (disk_name, path) = file_storage::split_reference(&job.file_path);
            let bytes = file_storage::disk_for_stored(disk_name)
                .await?
                .get_with_limit(path, MAX_IMPORT_PAYLOAD_BYTES as u64)
                .await
                .map_err(|_| laravel::Error::msg("Cannot read the Jira import file."))?;
            let default_key = job
                .mapping_config
                .get("default_project_key")
                .and_then(Value::as_str)
                .unwrap_or(match job.source_type {
                    ImportSourceType::JiraJson => "IMP",
                    ImportSourceType::JiraCsv => "CSV",
                })
                .to_owned();
            let default_name = job
                .mapping_config
                .get("default_project_name")
                .and_then(Value::as_str)
                .map(str::to_owned);

            let parsed = match job.source_type {
                ImportSourceType::JiraJson => {
                    sync_jira::archive::parse_jira_json(&bytes, &default_key, default_name.as_deref())
                }
                ImportSourceType::JiraCsv => {
                    sync_jira::archive::parse_jira_csv(&bytes, &default_key, default_name.as_deref())
                }
            };

            let archive = parsed.map_err(laravel::Error::msg)?;
            let revision = self.revision.or_abort(409)?;
            laravel::db::transaction(async |_| Box::pin(apply_archive(&mut job, archive, revision)).await).await
        }
        .await;

        let finish = laravel::now();
        match res {
            Ok(summary) => {
                let summary_val = serde_json::to_value(&summary).unwrap_or_else(|_| json!({}));
                update!(job {
                    status: ImportJobStatus::Completed,
                    progress_percent: 100,
                    summary: summary_val.clone(),
                    finished_at: Some(finish),
                })
                .await?;

                let _ = broadcast::private(format!("imports.{}", job.id))
                    .send(
                        "import.progress",
                        json!({
                            "import_job_id": job.id,
                            "status": "completed",
                            "progress_percent": 100,
                            "summary": summary_val,
                        }),
                    )
                    .await;
                Ok(())
            }
            Err(err) => {
                let err_str = err.to_string();
                let mut errors = job.error_log.as_array().cloned().unwrap_or_default();
                errors.push(Value::String(err_str.clone()));
                update!(job {
                    status: ImportJobStatus::Failed,
                    error_log: Value::Array(errors),
                    finished_at: Some(finish),
                })
                .await?;
                let _ = broadcast::private(format!("imports.{}", job.id))
                    .send(
                        "import.progress",
                        json!({
                            "import_job_id": job.id,
                            "status": "failed",
                            "error": err_str,
                        }),
                    )
                    .await;
                Ok(())
            }
        }
    }
}
