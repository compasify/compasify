pub(crate) static AGENT_ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) struct EnvRestore {
    prev: Vec<(&'static str, Option<String>)>,
    _guard: tokio::sync::MutexGuard<'static, ()>,
}

impl EnvRestore {
    pub(crate) async fn set(vars: &[(&'static str, String)]) -> Self {
        let guard = AGENT_ENV_LOCK.lock().await;
        let prev = vars.iter().map(|(k, _)| (*k, std::env::var(k).ok())).collect();
        for (k, v) in vars {
            // SAFETY: serialized via AGENT_ENV_LOCK across tests in this binary.
            unsafe { std::env::set_var(k, v) };
        }
        Self { prev, _guard: guard }
    }
}

impl Drop for EnvRestore {
    fn drop(&mut self) {
        for (k, prev) in &self.prev {
            // SAFETY: serialized via AGENT_ENV_LOCK across tests in this binary.
            unsafe {
                match prev {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
    }
}

#[cfg(feature = "agent-runtime")]
#[path = "agents/approvals.rs"]
mod approvals;
#[path = "agents/limits.rs"]
mod limits;
#[path = "agents/project_memory_assistant.rs"]
mod project_memory_assistant;
#[cfg(feature = "agent-runtime")]
#[path = "agents/runs.rs"]
mod runs;
#[path = "agents/work_protocol_and_parity.rs"]
mod work_protocol_and_parity;
