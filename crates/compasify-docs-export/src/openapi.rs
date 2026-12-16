use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value, json};

use compasify_richtext::tiptap;

pub const MAX_OPENAPI_SPEC_BYTES: usize = 1_048_576;
pub const MAX_JSON_DEPTH: usize = 64;
pub const MAX_REF_DEPTH: usize = 16;
const MAX_YAML_ANCHORS_OR_ALIASES: usize = 64;
const MAX_YAML_NODES: usize = 100_000;
const REMOTE_SPEC_TIMEOUT_SECS: u64 = 10;

const HTTP_METHODS: &[&str] = &["get", "post", "put", "patch", "delete", "options", "head", "trace"];

#[derive(Debug, thiserror::Error)]
pub enum OpenApiError {
    #[error("{0}")]
    InvalidSpec(String),
    #[error("{0}")]
    SsrfBlocked(String),
    #[error("{0}")]
    FetchFailed(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenApiInfo {
    pub title: String,
    pub version: String,
    pub description_html: String,
    pub description_text: String,
    pub terms_of_service: Option<String>,
    pub contact_name: Option<String>,
    pub contact_url: Option<String>,
    pub license_name: Option<String>,
    pub license_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenApiServer {
    pub url: String,
    pub description_html: String,
    pub description_text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenApiTag {
    pub name: String,
    pub description_html: String,
    pub description_text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenApiParameter {
    pub name: String,
    #[serde(rename = "in")]
    pub location: String,
    pub required: bool,
    pub deprecated: bool,
    pub description_html: String,
    pub description_text: String,
    pub schema: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenApiMediaType {
    pub media_type: String,
    pub schema: Value,
    pub example: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenApiRequestBody {
    pub required: bool,
    pub description_html: String,
    pub description_text: String,
    pub content: Vec<OpenApiMediaType>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenApiResponse {
    pub status: String,
    pub description_html: String,
    pub description_text: String,
    pub content: Vec<OpenApiMediaType>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenApiEndpoint {
    pub id: String,
    pub method: String,
    pub path: String,
    pub operation_id: Option<String>,
    pub summary: Option<String>,
    pub summary_html: Option<String>,
    pub description_html: String,
    pub description_text: String,
    pub deprecated: bool,
    pub tags: Vec<String>,
    pub parameters: Vec<OpenApiParameter>,
    pub request_body: Option<OpenApiRequestBody>,
    pub responses: Vec<OpenApiResponse>,
    pub curl_example: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParsedOpenApiSpec {
    pub openapi_version: String,
    pub info: OpenApiInfo,
    pub servers: Vec<OpenApiServer>,
    pub tags: Vec<OpenApiTag>,
    pub endpoints: Vec<OpenApiEndpoint>,
    pub schemas: BTreeMap<String, Value>,
}

pub async fn fetch_remote_spec(raw_url: &str) -> Result<String, OpenApiError> {
    let url = raw_url.trim();
    if !tiptap::is_safe_url(url) {
        return Err(OpenApiError::SsrfBlocked(
            "OpenAPI spec URL must use http:// or https://.".to_owned(),
        ));
    }
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return Err(OpenApiError::SsrfBlocked(
            "OpenAPI spec URL must use http:// or https://.".to_owned(),
        ));
    }

    let validated = SsrfPolicy::strict()
        .validate_http_url_with_dns(url)
        .await
        .map_err(|err| OpenApiError::SsrfBlocked(format!("OpenAPI spec URL blocked by SSRF policy: {err}")))?;

    let client = SelfHostedHttpClient::build_client(
        &SelfHostedTlsConfig {
            custom_ca_pem: None,
            allow_insecure_tls: false,
            timeout_secs: REMOTE_SPEC_TIMEOUT_SECS,
        },
        Some(&validated),
    )
    .map_err(|err| OpenApiError::FetchFailed(format!("Failed to build HTTP client: {err}")))?;

    let send_fut = client
        .get(&validated.url)
        .header("Accept", "application/json, application/yaml, text/yaml, */*")
        .send();

    let mut resp = tokio::time::timeout(Duration::from_secs(REMOTE_SPEC_TIMEOUT_SECS), send_fut)
        .await
        .map_err(|_| OpenApiError::FetchFailed("OpenAPI spec request timed out.".to_owned()))?
        .map_err(|err| OpenApiError::FetchFailed(format!("Failed to fetch OpenAPI spec: {err}")))?;

    if !resp.status().is_success() {
        return Err(OpenApiError::FetchFailed(format!(
            "Remote OpenAPI endpoint returned HTTP {}.",
            resp.status().as_u16()
        )));
    }

    if let Some(cl) = resp.content_length()
        && cl > MAX_OPENAPI_SPEC_BYTES as u64
    {
        return Err(OpenApiError::InvalidSpec(format!(
            "OpenAPI spec exceeds the {} byte size limit.",
            MAX_OPENAPI_SPEC_BYTES
        )));
    }

    let mut buf = Vec::new();
    loop {
        let next = tokio::time::timeout(Duration::from_secs(REMOTE_SPEC_TIMEOUT_SECS), resp.chunk())
            .await
            .map_err(|_| OpenApiError::FetchFailed("OpenAPI spec stream timed out.".to_owned()))?
            .map_err(|err| OpenApiError::FetchFailed(format!("Failed reading OpenAPI spec stream: {err}")))?;
        let Some(chunk) = next else {
            break;
        };
        if buf.len() + chunk.len() > MAX_OPENAPI_SPEC_BYTES {
            return Err(OpenApiError::InvalidSpec(format!(
                "OpenAPI spec exceeds the {} byte size limit.",
                MAX_OPENAPI_SPEC_BYTES
            )));
        }
        buf.extend_from_slice(&chunk);
    }

    let text = String::from_utf8(buf)
        .map_err(|_| OpenApiError::InvalidSpec("Remote OpenAPI spec must be valid UTF-8.".to_owned()))?;
    Ok(text)
}

pub fn parse_openapi_spec(raw_spec: &str) -> Result<ParsedOpenApiSpec, OpenApiError> {
    if raw_spec.len() > MAX_OPENAPI_SPEC_BYTES {
        return Err(OpenApiError::InvalidSpec(format!(
            "OpenAPI spec exceeds the {} byte size limit.",
            MAX_OPENAPI_SPEC_BYTES
        )));
    }
    let trimmed = raw_spec.trim();
    if trimmed.is_empty() {
        return Err(OpenApiError::InvalidSpec("OpenAPI spec cannot be empty.".to_owned()));
    }

    let root = parse_yaml_or_json_bounded(trimmed)?;
    let root_obj = root
        .as_object()
        .ok_or_else(|| OpenApiError::InvalidSpec("OpenAPI document root must be an object.".to_owned()))?;

    let openapi_version = root_obj
        .get("openapi")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| v.starts_with("3."))
        .ok_or_else(|| {
            OpenApiError::InvalidSpec("Document must declare an OpenAPI 3.x version (`openapi: \"3.x\"`).".to_owned())
        })?
        .to_owned();

    let info_val = root_obj.get("info").and_then(Value::as_object);
    let title = info_val
        .and_then(|i| i.get("title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("API Specification")
        .chars()
        .take(200)
        .collect::<String>();
    let version = info_val
        .and_then(|i| i.get("version"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("1.0.0")
        .chars()
        .take(64)
        .collect::<String>();
    let (info_desc_html, info_desc_text) = sanitize_rich_text(
        info_val
            .and_then(|i| i.get("description"))
            .and_then(Value::as_str)
            .unwrap_or(""),
    );
    let terms_of_service = info_val
        .and_then(|i| i.get("termsOfService"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| tiptap::is_safe_url(u))
        .map(str::to_owned);
    let contact_obj = info_val.and_then(|i| i.get("contact")).and_then(Value::as_object);
    let contact_name = contact_obj
        .and_then(|c| c.get("name"))
        .and_then(Value::as_str)
        .map(|s| s.trim().chars().take(120).collect::<String>())
        .filter(|s| !s.is_empty());
    let contact_url = contact_obj
        .and_then(|c| c.get("url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| tiptap::is_safe_url(u))
        .map(str::to_owned);
    let license_obj = info_val.and_then(|i| i.get("license")).and_then(Value::as_object);
    let license_name = license_obj
        .and_then(|l| l.get("name"))
        .and_then(Value::as_str)
        .map(|s| s.trim().chars().take(120).collect::<String>())
        .filter(|s| !s.is_empty());
    let license_url = license_obj
        .and_then(|l| l.get("url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| tiptap::is_safe_url(u))
        .map(str::to_owned);

    let info = OpenApiInfo {
        title,
        version,
        description_html: info_desc_html,
        description_text: info_desc_text,
        terms_of_service,
        contact_name,
        contact_url,
        license_name,
        license_url,
    };

    let mut servers = Vec::new();
    if let Some(raw_servers) = root_obj.get("servers").and_then(Value::as_array) {
        for srv in raw_servers.iter().take(20) {
            let Some(srv_obj) = srv.as_object() else {
                continue;
            };
            let Some(srv_url) = srv_obj
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
            else {
                continue;
            };
            let (desc_html, desc_text) =
                sanitize_rich_text(srv_obj.get("description").and_then(Value::as_str).unwrap_or(""));
            servers.push(OpenApiServer {
                url: srv_url.chars().take(500).collect(),
                description_html: desc_html,
                description_text: desc_text,
            });
        }
    }

    let base_server_url = servers
        .first()
        .map(|s| s.url.as_str())
        .unwrap_or("https://api.example.com");

    let mut tags = Vec::new();
    if let Some(raw_tags) = root_obj.get("tags").and_then(Value::as_array) {
        for tag in raw_tags.iter().take(100) {
            let Some(tag_obj) = tag.as_object() else {
                continue;
            };
            let Some(name) = tag_obj
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let (desc_html, desc_text) =
                sanitize_rich_text(tag_obj.get("description").and_then(Value::as_str).unwrap_or(""));
            tags.push(OpenApiTag {
                name: name.chars().take(120).collect(),
                description_html: desc_html,
                description_text: desc_text,
            });
        }
    }

    let mut endpoints = Vec::new();
    if let Some(paths_obj) = root_obj.get("paths").and_then(Value::as_object) {
        for (path_key, raw_path_item) in paths_obj {
            let mut visited = HashSet::new();
            let path_item = resolve_local_refs(raw_path_item, &root, 0, &mut visited);
            let Some(path_obj) = path_item.as_object() else {
                continue;
            };

            let path_params = parse_parameters(path_obj.get("parameters"), &root);

            for &method in HTTP_METHODS {
                let Some(raw_op) = path_obj.get(method) else {
                    continue;
                };
                let mut op_visited = HashSet::new();
                let op_val = resolve_local_refs(raw_op, &root, 0, &mut op_visited);
                let Some(op_obj) = op_val.as_object() else {
                    continue;
                };

                let operation_id = op_obj
                    .get("operationId")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().chars().take(120).collect::<String>())
                    .filter(|s| !s.is_empty());

                let (summary_opt, summary_html_opt) = match op_obj.get("summary").and_then(Value::as_str) {
                    Some(raw_sum) if !raw_sum.trim().is_empty() => {
                        let (html, text) = sanitize_rich_text(raw_sum);
                        let clean_text = (!text.is_empty()).then_some(text);
                        let clean_html = clean_text.as_ref().map(|_| html);
                        (clean_text, clean_html)
                    }
                    _ => (None, None),
                };

                let (description_html, description_text) =
                    sanitize_rich_text(op_obj.get("description").and_then(Value::as_str).unwrap_or(""));

                let deprecated = op_obj.get("deprecated").and_then(Value::as_bool) == Some(true);
                let op_tags: Vec<String> = op_obj
                    .get("tags")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(|s| s.trim().chars().take(80).collect::<String>())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();

                let mut merged_params = path_params.clone();
                for op_param in parse_parameters(op_obj.get("parameters"), &root) {
                    if let Some(existing) = merged_params
                        .iter_mut()
                        .find(|p| p.name == op_param.name && p.location == op_param.location)
                    {
                        *existing = op_param;
                    } else {
                        merged_params.push(op_param);
                    }
                }

                let request_body = op_obj.get("requestBody").and_then(|rb| parse_request_body(rb, &root));

                let responses = parse_responses(op_obj.get("responses"), &root);

                let method_upper = method.to_ascii_uppercase();
                let curl_example = build_curl_example(
                    base_server_url,
                    &method_upper,
                    path_key,
                    &merged_params,
                    request_body.as_ref(),
                );

                endpoints.push(OpenApiEndpoint {
                    id: format!("{method_upper}:{path_key}"),
                    method: method_upper,
                    path: path_key.clone(),
                    operation_id,
                    summary: summary_opt,
                    summary_html: summary_html_opt,
                    description_html,
                    description_text,
                    deprecated,
                    tags: op_tags,
                    parameters: merged_params,
                    request_body,
                    responses,
                    curl_example,
                });
            }
        }
    }

    let mut schemas = BTreeMap::new();
    if let Some(raw_schemas) = root_obj
        .get("components")
        .and_then(|c| c.get("schemas"))
        .and_then(Value::as_object)
    {
        for (name, raw_schema) in raw_schemas {
            let mut visited = HashSet::new();
            let resolved = resolve_local_refs(raw_schema, &root, 0, &mut visited);
            let sanitized = sanitize_schema_descriptions(&resolved, 0);
            schemas.insert(name.clone(), sanitized);
        }
    }

    Ok(ParsedOpenApiSpec {
        openapi_version,
        info,
        servers,
        tags,
        endpoints,
        schemas,
    })
}

fn parse_yaml_or_json_bounded(trimmed: &str) -> Result<Value, OpenApiError> {
    if trimmed.starts_with('{') {
        let val: Value = serde_json::from_str(trimmed)
            .map_err(|err| OpenApiError::InvalidSpec(format!("Invalid OpenAPI JSON: {err}")))?;
        validate_json_depth(&val, 0)?;
        return Ok(val);
    }

    let anchor_or_alias_count = count_yaml_anchors_and_aliases(trimmed);
    if anchor_or_alias_count > MAX_YAML_ANCHORS_OR_ALIASES {
        return Err(OpenApiError::InvalidSpec(format!(
            "YAML document exceeds the maximum limit of {MAX_YAML_ANCHORS_OR_ALIASES} anchors/aliases."
        )));
    }

    let yml_val: serde_yml::Value = serde_yml::from_str(trimmed)
        .map_err(|err| OpenApiError::InvalidSpec(format!("Invalid OpenAPI YAML: {err}")))?;

    let mut node_budget = MAX_YAML_NODES;
    yaml_to_json(&yml_val, 0, &mut node_budget)
}

fn count_yaml_anchors_and_aliases(raw: &str) -> usize {
    let mut count = 0_usize;
    for line in raw.lines() {
        let mut in_single = false;
        let mut in_double = false;
        let mut escaped = false;
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if escaped {
                escaped = false;
                i += 1;
                continue;
            }
            if b == b'\\' && in_double {
                escaped = true;
                i += 1;
                continue;
            }
            if in_single && b == b'\'' && bytes.get(i + 1) == Some(&b'\'') {
                i += 2;
                continue;
            }
            if b == b'\'' && !in_double {
                in_single = !in_single;
            } else if b == b'"' && !in_single {
                in_double = !in_double;
            } else if !in_single && !in_double && b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
                break;
            } else if !in_single
                && !in_double
                && (b == b'&' || b == b'*')
                && (i == 0
                    || bytes[i - 1].is_ascii_whitespace()
                    || matches!(bytes[i - 1], b':' | b'-' | b'[' | b'{' | b','))
                && bytes
                    .get(i + 1)
                    .is_some_and(|next| next.is_ascii_alphanumeric() || *next == b'_')
            {
                count += 1;
            }
            i += 1;
        }
    }
    count
}

fn validate_json_depth(val: &Value, depth: usize) -> Result<(), OpenApiError> {
    if depth > MAX_JSON_DEPTH {
        return Err(OpenApiError::InvalidSpec(format!(
            "OpenAPI document exceeds maximum nesting depth of {MAX_JSON_DEPTH}."
        )));
    }
    match val {
        Value::Array(arr) => {
            for item in arr {
                validate_json_depth(item, depth + 1)?;
            }
        }
        Value::Object(map) => {
            for v in map.values() {
                validate_json_depth(v, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn yaml_to_json(val: &serde_yml::Value, depth: usize, budget: &mut usize) -> Result<Value, OpenApiError> {
    if depth > MAX_JSON_DEPTH {
        return Err(OpenApiError::InvalidSpec(format!(
            "OpenAPI YAML exceeds maximum nesting depth of {MAX_JSON_DEPTH}."
        )));
    }
    if *budget == 0 {
        return Err(OpenApiError::InvalidSpec(
            "OpenAPI YAML expansion exceeds maximum node budget.".to_owned(),
        ));
    }
    *budget -= 1;

    match val {
        serde_yml::Value::Null => Ok(Value::Null),
        serde_yml::Value::Bool(b) => Ok(Value::Bool(*b)),
        serde_yml::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(Value::Number(Number::from(i)))
            } else if let Some(u) = n.as_u64() {
                Ok(Value::Number(Number::from(u)))
            } else if let Some(f) = n.as_f64() {
                Ok(Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null))
            } else {
                Ok(Value::Null)
            }
        }
        serde_yml::Value::String(s) => Ok(Value::String(s.clone())),
        serde_yml::Value::Sequence(seq) => {
            let mut out = Vec::with_capacity(seq.len());
            for item in seq {
                out.push(yaml_to_json(item, depth + 1, budget)?);
            }
            Ok(Value::Array(out))
        }
        serde_yml::Value::Mapping(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                let key = yaml_key_to_string(k);
                out.insert(key, yaml_to_json(v, depth + 1, budget)?);
            }
            Ok(Value::Object(out))
        }
        serde_yml::Value::Tagged(tagged) => yaml_to_json(&tagged.value, depth + 1, budget),
    }
}

fn yaml_key_to_string(key: &serde_yml::Value) -> String {
    match key {
        serde_yml::Value::String(s) => s.clone(),
        serde_yml::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(f) = n.as_f64() {
                f.to_string()
            } else {
                String::new()
            }
        }
        serde_yml::Value::Bool(b) => b.to_string(),
        serde_yml::Value::Null => "null".to_owned(),
        serde_yml::Value::Tagged(t) => yaml_key_to_string(&t.value),
        _ => serde_yml::to_string(key).unwrap_or_default().trim().to_owned(),
    }
}

fn resolve_local_refs(val: &Value, root: &Value, depth: usize, visited: &mut HashSet<String>) -> Value {
    if depth > MAX_REF_DEPTH {
        return val.clone();
    }
    match val {
        Value::Object(map) => {
            if let Some(ref_str) = map.get("$ref").and_then(Value::as_str) {
                let trimmed = ref_str.trim();
                if !trimmed.starts_with("#/") {
                    return json!({ "external_ref_blocked": trimmed });
                }
                if !visited.insert(trimmed.to_owned()) {
                    return json!({ "circular_ref": trimmed });
                }
                let target = resolve_json_pointer(root, trimmed).cloned();
                let resolved = match target {
                    Some(t) => resolve_local_refs(&t, root, depth + 1, visited),
                    None => json!({ "unresolved_ref": trimmed }),
                };
                visited.remove(trimmed);
                return resolved;
            }
            let mut out = Map::new();
            for (k, v) in map {
                out.insert(k.clone(), resolve_local_refs(v, root, depth + 1, visited));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|item| resolve_local_refs(item, root, depth + 1, visited))
                .collect(),
        ),
        _ => val.clone(),
    }
}

fn resolve_json_pointer<'a>(root: &'a Value, pointer: &str) -> Option<&'a Value> {
    let rest = pointer.strip_prefix("#/")?;
    let mut cur = root;
    for raw_seg in rest.split('/') {
        let seg = raw_seg.replace("~1", "/").replace("~0", "~");
        match cur {
            Value::Object(map) => {
                cur = map.get(&seg)?;
            }
            Value::Array(arr) => {
                let idx = seg.parse::<usize>().ok()?;
                cur = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(cur)
}

fn sanitize_schema_descriptions(val: &Value, depth: usize) -> Value {
    if depth > MAX_JSON_DEPTH {
        return Value::Null;
    }
    match val {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                if matches!(k.as_str(), "description" | "summary")
                    && let Some(raw_str) = v.as_str()
                {
                    let (html, text) = sanitize_rich_text(raw_str);
                    out.insert(k.clone(), Value::String(text));
                    out.insert(format!("{k}_html"), Value::String(html));
                    continue;
                }
                out.insert(k.clone(), sanitize_schema_descriptions(v, depth + 1));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|item| sanitize_schema_descriptions(item, depth + 1))
                .collect(),
        ),
        _ => val.clone(),
    }
}

fn parse_parameters(raw_params: Option<&Value>, root: &Value) -> Vec<OpenApiParameter> {
    let Some(arr) = raw_params.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut params = Vec::new();
    for raw in arr.iter().take(100) {
        let mut visited = HashSet::new();
        let resolved = resolve_local_refs(raw, root, 0, &mut visited);
        let Some(obj) = resolved.as_object() else {
            continue;
        };
        let Some(name) = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let location = match obj.get("in").and_then(Value::as_str).map(str::trim) {
            Some(l @ ("query" | "path" | "header" | "cookie")) => l.to_owned(),
            _ => "query".to_owned(),
        };
        let required = location == "path" || obj.get("required").and_then(Value::as_bool) == Some(true);
        let deprecated = obj.get("deprecated").and_then(Value::as_bool) == Some(true);
        let (description_html, description_text) =
            sanitize_rich_text(obj.get("description").and_then(Value::as_str).unwrap_or(""));
        let schema = obj
            .get("schema")
            .map(|s| {
                let mut v = HashSet::new();
                let r = resolve_local_refs(s, root, 0, &mut v);
                sanitize_schema_descriptions(&r, 0)
            })
            .unwrap_or_else(|| json!({ "type": "string" }));

        params.push(OpenApiParameter {
            name: name.chars().take(120).collect(),
            location,
            required,
            deprecated,
            description_html,
            description_text,
            schema,
        });
    }
    params
}

fn parse_request_body(raw_body: &Value, root: &Value) -> Option<OpenApiRequestBody> {
    let mut visited = HashSet::new();
    let resolved = resolve_local_refs(raw_body, root, 0, &mut visited);
    let obj = resolved.as_object()?;
    let required = obj.get("required").and_then(Value::as_bool) == Some(true);
    let (description_html, description_text) =
        sanitize_rich_text(obj.get("description").and_then(Value::as_str).unwrap_or(""));
    let content = parse_media_content(obj.get("content"), root);
    Some(OpenApiRequestBody {
        required,
        description_html,
        description_text,
        content,
    })
}

fn parse_responses(raw_responses: Option<&Value>, root: &Value) -> Vec<OpenApiResponse> {
    let Some(map) = raw_responses.and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (status, raw_resp) in map {
        let mut visited = HashSet::new();
        let resolved = resolve_local_refs(raw_resp, root, 0, &mut visited);
        let Some(obj) = resolved.as_object() else {
            continue;
        };
        let (description_html, description_text) =
            sanitize_rich_text(obj.get("description").and_then(Value::as_str).unwrap_or(""));
        let content = parse_media_content(obj.get("content"), root);
        out.push(OpenApiResponse {
            status: status.chars().take(32).collect(),
            description_html,
            description_text,
            content,
        });
    }
    out
}

fn parse_media_content(raw_content: Option<&Value>, root: &Value) -> Vec<OpenApiMediaType> {
    let Some(map) = raw_content.and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (media_type, raw_media) in map {
        let Some(obj) = raw_media.as_object() else {
            continue;
        };
        let schema = obj
            .get("schema")
            .map(|s| {
                let mut visited = HashSet::new();
                let r = resolve_local_refs(s, root, 0, &mut visited);
                sanitize_schema_descriptions(&r, 0)
            })
            .unwrap_or_else(|| json!({}));
        let example = obj.get("example").cloned().or_else(|| {
            obj.get("examples")
                .and_then(Value::as_object)
                .and_then(|ex_map| ex_map.values().next())
                .and_then(|first| {
                    let mut v = HashSet::new();
                    let r = resolve_local_refs(first, root, 0, &mut v);
                    r.get("value").cloned()
                })
        });
        out.push(OpenApiMediaType {
            media_type: media_type.chars().take(120).collect(),
            schema,
            example,
        });
    }
    out
}

pub fn sanitize_rich_text(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (String::new(), String::new());
    }
    let res = if contains_html_markup(trimmed) {
        tiptap::html_to_doc(trimmed, &Default::default())
    } else {
        tiptap::markdown_to_doc(trimmed, &Default::default())
    };
    let sanitized = tiptap::sanitize_doc_for_page(&res.doc);
    let html = tiptap::to_clean_html("", &sanitized, false, &HashMap::new());
    let text = tiptap::extract_text(&sanitized);
    (html, text)
}

fn contains_html_markup(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut in_backticks = false;
    for i in 0..bytes.len() {
        if bytes[i] == b'`' {
            in_backticks = !in_backticks;
            continue;
        }
        if !in_backticks && bytes[i] == b'<' {
            let next = bytes.get(i + 1).copied();
            if matches!(next, Some(b'a'..=b'z' | b'A'..=b'Z' | b'/' | b'!')) {
                return true;
            }
        }
    }
    false
}

pub fn shell_escape_single_quotes(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| !c.is_control()).collect();
    format!("'{}'", clean.replace('\'', "'\\''"))
}

pub fn build_curl_example(
    base_url: &str,
    method: &str,
    path: &str,
    params: &[OpenApiParameter],
    request_body: Option<&OpenApiRequestBody>,
) -> String {
    let base = base_url.trim().trim_end_matches('/');
    let rel_path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };

    let mut full_url = if base.starts_with("http://") || base.starts_with("https://") {
        format!("{base}{rel_path}")
    } else {
        format!(
            "https://api.example.com{}{rel_path}",
            if base.starts_with('/') { base } else { "" }
        )
    };

    let query_parts: Vec<String> = params
        .iter()
        .filter(|p| p.location == "query")
        .take(5)
        .map(|p| format!("{}=<{}>", p.name, p.name))
        .collect();
    if !query_parts.is_empty() {
        full_url.push('?');
        full_url.push_str(&query_parts.join("&"));
    }

    let mut parts = vec![format!("curl -X {method} {}", shell_escape_single_quotes(&full_url))];

    for p in params.iter().filter(|p| p.location == "header").take(5) {
        parts.push(format!(
            "-H {}",
            shell_escape_single_quotes(&format!("{}: <{}>", p.name, p.name))
        ));
    }

    if let Some(rb) = request_body
        && let Some(media) = rb
            .content
            .iter()
            .find(|m| m.media_type.contains("json"))
            .or_else(|| rb.content.first())
    {
        parts.push(format!(
            "-H {}",
            shell_escape_single_quotes(&format!("Content-Type: {}", media.media_type))
        ));
        let sample = media
            .example
            .clone()
            .unwrap_or_else(|| build_sample_from_schema(&media.schema, 0));
        let body_str = serde_json::to_string(&sample).unwrap_or_else(|_| "{}".to_owned());
        parts.push(format!("-d {}", shell_escape_single_quotes(&body_str)));
    }

    parts.join(" \\\n  ")
}

fn build_sample_from_schema(schema: &Value, depth: usize) -> Value {
    if depth >= 4 {
        return json!({});
    }
    if let Some(ex) = schema.get("example") {
        return ex.clone();
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("string") => json!("string"),
        Some("integer") => json!(0),
        Some("number") => json!(0.0),
        Some("boolean") => json!(false),
        Some("array") => {
            let item = schema
                .get("items")
                .map(|i| build_sample_from_schema(i, depth + 1))
                .unwrap_or(Value::Null);
            Value::Array(vec![item])
        }
        Some("object") | None => {
            if let Some(props) = schema.get("properties").and_then(Value::as_object) {
                let mut out = Map::new();
                for (k, v) in props.iter().take(12) {
                    out.insert(k.clone(), build_sample_from_schema(v, depth + 1));
                }
                Value::Object(out)
            } else {
                json!({})
            }
        }
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_yaml_with_integer_status_keys_and_local_refs() {
        let yaml = r##"
openapi: "3.0.3"
info:
  title: Pets API
  version: "1.2.0"
  description: "**Manage** pets safely."
servers:
  - url: https://api.pets.example/v1
paths:
  /pets/{petId}:
    get:
      summary: Get pet
      parameters:
        - name: petId
          in: path
          required: true
          schema:
            type: integer
      responses:
        200:
          description: Found pet
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/Pet"
components:
  schemas:
    Pet:
      type: object
      properties:
        id:
          type: integer
        name:
          type: string
"##;

        let parsed = parse_openapi_spec(yaml).expect("YAML spec should parse");
        assert_eq!(parsed.info.title, "Pets API");
        assert_eq!(parsed.endpoints.len(), 1);
        let ep = &parsed.endpoints[0];
        assert_eq!(ep.method, "GET");
        assert_eq!(ep.path, "/pets/{petId}");
        assert_eq!(ep.responses.len(), 1);
        assert_eq!(ep.responses[0].status, "200");
        assert_eq!(
            ep.responses[0].content[0].schema["properties"]["name"]["type"],
            json!("string")
        );
        assert!(
            ep.curl_example
                .contains("curl -X GET 'https://api.pets.example/v1/pets/{petId}'")
        );
    }

    #[test]
    fn strips_xss_vectors_from_all_descriptions_and_summaries() {
        let spec = r#"
openapi: "3.0.3"
info:
  title: Unsafe Spec
  version: "1.0.0"
  description: '<p>Hello <script>alert(1)</script><img src="https://example.com/a.png" onerror="alert(2)"><svg onload="alert(3)"></svg></p>'
paths:
  /items:
    post:
      summary: 'Create <script>evil()</script> item'
      description: '<iframe src="https://evil.test"></iframe><a href="javascript:alert(4)">Click</a>'
      responses:
        201:
          description: '<img src="https://example.com/ok.png" onerror="fetch(1)">Created'
components:
  schemas:
    Item:
      type: object
      description: '<script>steal()</script>Schema doc'
"#;
        let parsed = parse_openapi_spec(spec).expect("Spec should parse after sanitization");
        let serialized = serde_json::to_string(&parsed).unwrap();
        let lower = serialized.to_ascii_lowercase();
        assert!(!lower.contains("<script"), "script tag leaked: {serialized}");
        assert!(!lower.contains("onerror="), "onerror leaked: {serialized}");
        assert!(!lower.contains("<iframe"), "iframe leaked: {serialized}");
        assert!(!lower.contains("<svg"), "svg leaked: {serialized}");
        assert!(!lower.contains("javascript:"), "javascript URL leaked: {serialized}");
    }

    #[test]
    fn blocks_external_refs_and_yaml_anchor_bombs() {
        let ext_ref_spec = r#"{
            "openapi": "3.0.3",
            "info": { "title": "ExtRef", "version": "1.0" },
            "paths": {
                "/secret": {
                    "get": {
                        "responses": {
                            "200": {
                                "description": "ok",
                                "content": {
                                    "application/json": {
                                        "schema": { "$ref": "file:///etc/passwd" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"#;
        let parsed = parse_openapi_spec(ext_ref_spec).expect("Spec should parse");
        assert_eq!(
            parsed.endpoints[0].responses[0].content[0].schema["external_ref_blocked"],
            json!("file:///etc/passwd")
        );

        let mut bomb = String::from("openapi: '3.0.3'\ninfo:\n  title: Bomb\n  version: '1'\npaths: {}\nx-anchors:\n");
        for i in 0..70 {
            bomb.push_str(&format!("  k{i}: &a{i} val\n"));
        }
        let err = parse_openapi_spec(&bomb).unwrap_err();
        assert!(err.to_string().contains("anchors/aliases"));

        // '#' inside quotes must not hide subsequent anchors on the same line,
        // and flow mapping '{&anchor ...}' delimiters must be counted.
        assert_eq!(
            count_yaml_anchors_and_aliases("title: \"foo # bar\" &real_anchor # *comment_alias\nflow: {&k1: *k1}"),
            3
        );
    }

    #[tokio::test]
    async fn blocks_ssrf_urls_before_network() {
        for blocked in [
            "http://127.0.0.1/openapi.json",
            "http://169.254.169.254/latest/meta-data/",
            "http://localhost:8080/api.yaml",
            "http://[::1]/api.yaml",
            "ftp://example.com/spec.yaml",
            "javascript:alert(1)",
        ] {
            let err = fetch_remote_spec(blocked).await.unwrap_err();
            assert!(
                matches!(err, OpenApiError::SsrfBlocked(_)),
                "expected SsrfBlocked for {blocked}, got {err:?}"
            );
        }
    }

    #[test]
    fn generates_shell_escaped_curl_commands() {
        let params = vec![
            OpenApiParameter {
                name: "limit".to_owned(),
                location: "query".to_owned(),
                required: false,
                deprecated: false,
                description_html: String::new(),
                description_text: String::new(),
                schema: json!({ "type": "integer" }),
            },
            OpenApiParameter {
                name: "X-Org'Token".to_owned(),
                location: "header".to_owned(),
                required: true,
                deprecated: false,
                description_html: String::new(),
                description_text: String::new(),
                schema: json!({ "type": "string" }),
            },
        ];
        let rb = OpenApiRequestBody {
            required: true,
            description_html: String::new(),
            description_text: String::new(),
            content: vec![OpenApiMediaType {
                media_type: "application/json".to_owned(),
                schema: json!({
                    "type": "object",
                    "properties": { "name": { "type": "string", "example": "O'Reilly" } }
                }),
                example: None,
            }],
        };
        let curl = build_curl_example("https://api.example.com", "POST", "/v1/books", &params, Some(&rb));
        assert!(curl.contains("curl -X POST 'https://api.example.com/v1/books?limit=<limit>'"));
        assert!(curl.contains("X-Org'\\''Token: <X-Org'\\''Token>'"));
        assert!(curl.contains("O'\\''Reilly"));
    }
}
