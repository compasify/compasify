//! A small, typed, transport-neutral catalog. Host applications still enforce
//! authentication, tenant policy, scopes, and the issue/lease fence.
use crate::CommandInput;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

pub const PROTOCOL_VERSION: &str = "2025-06-18";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Start,
    Status,
    Doc,
    Memory,
    Command,
    Continuations,
    ClaimContinuation,
}

impl Kind {
    const ALL: [Self; 7] = [
        Self::Start,
        Self::Status,
        Self::Doc,
        Self::Memory,
        Self::Command,
        Self::Continuations,
        Self::ClaimContinuation,
    ];

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Start => "agent_run_start",
            Self::Status => "agent_run_status",
            Self::Doc => "agent_run_doc",
            Self::Memory => "agent_run_memory",
            Self::Command => "agent_run_command",
            Self::Continuations => "agent_run_continuations",
            Self::ClaimContinuation => "agent_run_claim_continuation",
        }
    }

    pub const fn writes(self) -> bool {
        matches!(self, Self::Start | Self::Command | Self::ClaimContinuation)
    }

    pub fn visible(self, scopes: &[String]) -> bool {
        let has = |required| scopes.iter().any(|scope| scope == required);
        has("work:runs")
            && has("read:issues")
            && match self {
                Self::Doc => has("read:projects") && has("read:docs"),
                Self::Memory => has("read:projects"),
                Self::Command => has("write:issues"),
                _ => true,
            }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartInput {
    pub issue_id: i64,
    pub lease_id: i64,
    pub delivery: Option<DeliveryInput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryInput {
    pub id: i64,
    pub receipt: String,
}

impl DeliveryInput {
    pub fn valid(&self) -> bool {
        self.id > 0 && valid_receipt(&self.receipt)
    }
}

pub fn valid_receipt(s: &str) -> bool {
    s.strip_prefix("jcr_")
        .is_some_and(|body| body.len() == 48 && body.bytes().all(|b| b.is_ascii_alphanumeric()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimContinuation {
    pub lease_id: i64,
    pub observed_claims: i32,
}

impl ClaimContinuation {
    pub fn valid(&self) -> bool {
        self.lease_id > 0 && (0..=5).contains(&self.observed_claims)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunId {
    run_id: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunDoc {
    run_id: i64,
    doc_id: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunMemory {
    run_id: i64,
    memory_id: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunCommand {
    run_id: i64,
    input: CommandInput,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunClaim {
    run_id: i64,
    input: ClaimContinuation,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

pub enum Call {
    Start(StartInput),
    Status(i64),
    Doc(i64, i64),
    Memory(i64, i64),
    Command(i64, CommandInput),
    Continuations,
    ClaimContinuation(i64, ClaimContinuation),
}

fn decode<T: DeserializeOwned>(v: Value) -> Result<T, &'static str> {
    serde_json::from_value(v).map_err(|_| "Invalid or unexpected arguments")
}

fn positive(ids: &[i64]) -> Result<(), &'static str> {
    if ids.iter().all(|id| *id > 0) {
        Ok(())
    } else {
        Err("Invalid identifier")
    }
}

impl Call {
    pub fn parse(kind: Kind, args: Value) -> Result<Self, &'static str> {
        match kind {
            Kind::Start => {
                let v: StartInput = decode(args)?;
                positive(&[v.issue_id, v.lease_id])?;
                if v.delivery.as_ref().is_some_and(|d| !d.valid()) {
                    return Err("Invalid delivery claim");
                }
                Ok(Self::Start(v))
            }
            Kind::Status => {
                let v: RunId = decode(args)?;
                positive(&[v.run_id])?;
                Ok(Self::Status(v.run_id))
            }
            Kind::Doc => {
                let v: RunDoc = decode(args)?;
                positive(&[v.run_id, v.doc_id])?;
                Ok(Self::Doc(v.run_id, v.doc_id))
            }
            Kind::Memory => {
                let v: RunMemory = decode(args)?;
                positive(&[v.run_id, v.memory_id])?;
                Ok(Self::Memory(v.run_id, v.memory_id))
            }
            Kind::Command => {
                let mut v: RunCommand = decode(args)?;
                positive(&[v.run_id])?;
                if !v.input.normalize_and_validate() {
                    return Err("Invalid command");
                }
                Ok(Self::Command(v.run_id, v.input))
            }
            Kind::Continuations => {
                decode::<Empty>(args)?;
                Ok(Self::Continuations)
            }
            Kind::ClaimContinuation => {
                let v: RunClaim = decode(args)?;
                positive(&[v.run_id])?;
                if !v.input.valid() {
                    return Err("Invalid continuation claim");
                }
                Ok(Self::ClaimContinuation(v.run_id, v.input))
            }
        }
    }

    /// Canonical legacy REST adapter for CLI and stdio. HTTP dispatch uses the
    /// same typed Call and calls host actions directly, never this list of URLs.
    pub fn rest(&self) -> (String, Option<Value>) {
        match self {
            Self::Start(v) => {
                let mut body = json!({"issue_id":v.issue_id,"lease_id":v.lease_id});
                if let Some(d) = &v.delivery {
                    body["delivery"] = json!({"id":d.id,"receipt":d.receipt});
                }
                ("agent-runs".to_owned(), Some(body))
            }
            Self::Status(id) => (format!("agent-runs/{id}"), None),
            Self::Doc(id, doc) => (format!("agent-runs/{id}/docs/{doc}"), None),
            Self::Memory(id, memory) => (format!("agent-runs/{id}/memories/{memory}"), None),
            Self::Command(id, input) => (
                format!("agent-runs/{id}/commands"),
                Some(json!({
                    "operation_key":input.operation_key,"expected_revision":input.expected_revision,"action":input.action,
                })),
            ),
            Self::Continuations => ("agent-runs/continuations".to_owned(), None),
            Self::ClaimContinuation(id, input) => (
                format!("agent-runs/{id}/continuation"),
                Some(json!({
                    "lease_id":input.lease_id,"observed_claims":input.observed_claims,
                })),
            ),
        }
    }
}

pub fn tools(scopes: Option<&[String]>, local_preview: bool) -> Vec<Value> {
    Kind::ALL.into_iter().filter(|kind| scopes.is_none_or(|s| kind.visible(s))).map(|kind| {
        let id = json!({"type":"integer","minimum":1});
        let (description, required, mut props) = match kind {
            Kind::Start => ("Start a run using a current work lease", json!(["issue_id","lease_id"]), json!({
                "issue_id":id,"lease_id":id,"delivery":{"type":"object","required":["id","receipt"],"additionalProperties":false,
                    "properties":{"id":id,"receipt":{"type":"string","writeOnly":true,"minLength":52,"maxLength":52}}}
            })),
            Kind::Status => ("Read the current agent run ledger",json!(["run_id"]),json!({"run_id":id})),
            Kind::Doc => ("Read a visible project document and record its reference",json!(["run_id","doc_id"]),json!({"run_id":id,"doc_id":id})),
            Kind::Memory => ("Read an approved project memory and record its reference",json!(["run_id","memory_id"]),json!({"run_id":id,"memory_id":id})),
            Kind::Command => ("Preview or submit a bounded action for review",json!(["run_id","input"]),json!({
                "run_id":id,
                "input":{"type":"object","required":["operation_key","expected_revision","action"],"additionalProperties":false,"properties":{
                    "operation_key":{"type":"string","pattern":"^[a-zA-Z0-9._-]{1,96}$"},
                    "expected_revision":{"type":"string","pattern":"^[0-9a-f]{64}$"},
                    "action":{"oneOf":[
                        {"type":"object","required":["kind","summary"],"additionalProperties":false,"properties":{"kind":{"const":"summary"},"summary":{"type":"string","maxLength":255}}},
                        {"type":"object","required":["kind","body"],"additionalProperties":false,"properties":{"kind":{"const":"comment"},"body":{"type":"string","maxLength":8000}}},
                        {"type":"object","required":["kind","transition_id"],"additionalProperties":false,"properties":{"kind":{"const":"transition"},"transition_id":id}}
                    ]}
                }}
            })),
            Kind::Continuations => ("List available continuations without claiming them",json!([]),json!({})),
            Kind::ClaimContinuation => ("Claim a continuation using a fresh work lease before executing an approved command",json!(["run_id","input"]),json!({
                "run_id":id,"input":{"type":"object","additionalProperties":false,"required":["lease_id","observed_claims"],
                    "properties":{"lease_id":id,"observed_claims":{"type":"integer","minimum":0,"maximum":5}}}
            })),
        };
        if local_preview { props["dry_run"]=json!({"type":"boolean","description":"Show a local request preview without sending it"}); }
        json!({"name":kind.name(),"description":description,
            "inputSchema":{"type":"object","additionalProperties":false,"properties":props,"required":required}})
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_filters_scope_and_never_advertises_local_dry_run() {
        let scopes = ["work:runs", "read:issues"].map(str::to_owned);
        let visible = tools(Some(&scopes), false);
        assert!(visible.iter().any(|t| t["name"] == "agent_run_status"));
        for denied in ["agent_run_doc", "agent_run_memory", "agent_run_command"] {
            assert!(!visible.iter().any(|t| t["name"] == denied));
        }
        assert!(
            visible
                .iter()
                .all(|t| t["inputSchema"]["properties"].get("dry_run").is_none())
        );
        assert!(
            tools(None, true)
                .iter()
                .all(|t| t["inputSchema"]["properties"].get("dry_run").is_some())
        );
    }

    #[test]
    fn typed_call_cannot_select_a_host_or_smuggle_fields() {
        assert!(Call::parse(Kind::Status, json!({"run_id":1,"url":"http://not-a-target.invalid"})).is_err());
        assert!(
            Call::parse(
                Kind::Start,
                json!({"issue_id":1,"lease_id":1,"delivery":{"id":1,"receipt":"bad"}})
            )
            .is_err()
        );
        let c = Call::parse(Kind::Status, json!({"run_id":48})).unwrap();
        assert_eq!(c.rest(), ("agent-runs/48".to_owned(), None));
        let c = Call::parse(
            Kind::ClaimContinuation,
            json!({"run_id":48,"input":{"lease_id":5,"observed_claims":1}}),
        )
        .unwrap();
        assert_eq!(c.rest().0, "agent-runs/48/continuation");
    }
}
