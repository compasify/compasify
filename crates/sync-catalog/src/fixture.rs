//! Scripted wire reader for tests only. It cannot fall through to the network.
use super::{Adapter, Failure, Gate, Reader, Result, stable};
use integration_sync::Page;
use serde_json::Value;

struct Allowed;
#[async_trait::async_trait]
impl Gate for Allowed {
    async fn allowed(&self) -> bool {
        true
    }
}

pub async fn scan(client: &dyn Adapter, script: Vec<Value>) -> Result<Page> {
    let mut reader = Reader::new(client.site()?, &Allowed)?;
    reader.script = Some(script.into());
    let result = stable(client, &mut reader).await?;
    if reader.script.is_none_or(|s| !s.is_empty()) {
        return Err(Failure::Inconsistent);
    }
    Ok(result)
}
