use laravel::broadcast;
use laravel::model::update;
use laravel::queue::{Queueable, job};
use laravel::storage;
use serde_json::{Value, json};

use crate::actions::importer::jira_csv::run_jira_csv_import;
use crate::actions::importer::jira_json::run_jira_json_import;
use crate::models::{ImportJob, ImportJobStatus, ImportSourceType};

#[derive(Clone, Debug, Queueable)]
pub struct ImportJiraArchive {
    pub import_job_id: u64,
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

        let bytes = storage::disk("local")?.get(&job.file_path).await?;
        let res = match job.source_type {
            ImportSourceType::JiraJson => run_jira_json_import(&mut job, &bytes).await,
            ImportSourceType::JiraCsv => run_jira_csv_import(&mut job, &bytes).await,
        };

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
