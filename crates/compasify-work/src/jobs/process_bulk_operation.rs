use laravel::broadcast;
use laravel::model::update;
use laravel::queue::{Queueable, job};
use serde_json::json;

use crate::actions::issues::bulk::{
    BulkEditPayload, BulkInput, BulkLinkPayload, BulkMovePayload, BulkOperationKind, BulkTransitionPayload,
    execute_bulk,
};
use crate::events::BulkJobProgressUpdated;
use crate::models::{BulkJobStatus, BulkOperationJob, User};

const CHUNK_SIZE: usize = 50;

#[derive(Queueable)]
pub struct ProcessBulkOperationJob {
    pub bulk_job_id: u64,
}

#[job(tries = 2)]
impl ProcessBulkOperationJob {
    pub async fn handle(self) -> laravel::Result<()> {
        let Some(mut job) = BulkOperationJob::find(self.bulk_job_id).await? else {
            return Ok(());
        };
        let Some(actor) = User::find(job.user_id).await? else {
            update!(job {
                status: BulkJobStatus::Failed,
                error_message: Some("Initiating user no longer exists."),
                completed_at: Some(laravel::now()),
            })
            .await?;
            return Ok(());
        };

        let operation: BulkOperationKind = match serde_json::from_value(json!(job.operation)) {
            Ok(op) => op,
            Err(_) => {
                update!(job {
                    status: BulkJobStatus::Failed,
                    error_message: Some("Unknown bulk operation kind."),
                    completed_at: Some(laravel::now()),
                })
                .await?;
                return Ok(());
            }
        };

        let issue_ids: Vec<u64> = job
            .payload
            .get("issue_ids")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let edit: Option<BulkEditPayload> = job
            .payload
            .get("edit")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let transition: Option<BulkTransitionPayload> = job
            .payload
            .get("transition")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let move_payload: Option<BulkMovePayload> = job
            .payload
            .get("move")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let link_payload: Option<BulkLinkPayload> = job
            .payload
            .get("link")
            .and_then(|v| serde_json::from_value(v.clone()).ok());

        update!(job {
            status: BulkJobStatus::Running,
            total_count: issue_ids.len() as i32,
            processed_count: 0,
            succeeded_count: 0,
            failed_count: 0,
            started_at: Some(laravel::now()),
        })
        .await?;

        let mut total_succeeded = Vec::<u64>::new();
        let mut total_failed = Vec::<serde_json::Value>::new();
        let mut processed = 0_i32;

        for chunk in issue_ids.chunks(CHUNK_SIZE) {
            let chunk_res = execute_bulk(
                &actor,
                job.organization_id,
                BulkInput {
                    operation,
                    issue_ids: chunk.to_vec(),
                    edit: edit.clone(),
                    transition: transition.clone(),
                    move_payload: move_payload.clone(),
                    link_payload: link_payload.clone(),
                },
            )
            .await;

            match chunk_res {
                Ok(res) => {
                    total_succeeded.extend(res.succeeded_ids);
                    for f in res.failed {
                        if total_failed.len() < 100 {
                            total_failed.push(json!({
                                "issue_id": f.issue_id,
                                "key": f.key,
                                "error": f.error,
                            }));
                        }
                    }
                    processed += chunk.len() as i32;
                }
                Err(err) => {
                    let msg = format!("{err:?}");
                    for &id in chunk {
                        if total_failed.len() < 100 {
                            total_failed.push(json!({
                                "issue_id": id,
                                "key": "",
                                "error": msg,
                            }));
                        }
                    }
                    processed += chunk.len() as i32;
                }
            }

            let succ_cnt = total_succeeded.len() as i32;
            let fail_cnt = (processed - succ_cnt).max(0);
            update!(job {
                processed_count: processed,
                succeeded_count: succ_cnt,
                failed_count: fail_cnt,
            })
            .await?;

            let _ = broadcast::event(BulkJobProgressUpdated {
                job_id: job.id,
                status: "running".into(),
                total_count: job.total_count,
                processed_count: processed,
                succeeded_count: succ_cnt,
                failed_count: fail_cnt,
            })
            .await;
        }

        let final_succ = total_succeeded.len() as i32;
        let final_fail = (processed - final_succ).max(0);
        update!(job {
            status: BulkJobStatus::Completed,
            processed_count: processed,
            succeeded_count: final_succ,
            failed_count: final_fail,
            result_summary: json!({
                "succeeded_count": final_succ,
                "failed_count": final_fail,
                "failed_sample": total_failed,
            }),
            completed_at: Some(laravel::now()),
        })
        .await?;

        let _ = broadcast::event(BulkJobProgressUpdated {
            job_id: job.id,
            status: "completed".into(),
            total_count: job.total_count,
            processed_count: processed,
            succeeded_count: final_succ,
            failed_count: final_fail,
        })
        .await;

        Ok(())
    }
}
