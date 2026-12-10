use laravel::http::header;
use laravel::prelude::*;

use crate::services::openapi::build_openapi_spec;

pub async fn spec() -> Json<serde_json::Value> {
    let url = &laravel::config().app.url;
    Json(build_openapi_spec(url))
}

pub async fn docs() -> Response {
    let spec_json = serde_json::to_string_pretty(&build_openapi_spec(&laravel::config().app.url))
        .unwrap_or_else(|_| "{}".to_owned());

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>Compasify REST API v1 — OpenAPI Docs</title>
<style>
  body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; margin: 0; background: #0f172a; color: #e2e8f0; }}
  header {{ background: #1e293b; border-bottom: 1px solid #334155; padding: 16px 24px; display: flex; justify-content: space-between; align-items: center; }}
  .badge {{ background: #0c66e4; color: #fff; font-size: 12px; font-weight: 700; padding: 3px 8px; border-radius: 6px; }}
  main {{ max-width: 1120px; margin: 24px auto; padding: 0 20px 60px; }}
  .card {{ background: #1e293b; border: 1px solid #334155; border-radius: 10px; padding: 16px; margin-bottom: 16px; }}
  .method {{ font-family: monospace; font-weight: 700; font-size: 12px; padding: 3px 8px; border-radius: 4px; margin-right: 8px; }}
  .GET {{ background: #065f46; color: #6ee7b7; }}
  .POST {{ background: #1d4ed8; color: #bfdbfe; }}
  .PATCH {{ background: #92400e; color: #fde68a; }}
  .DELETE {{ background: #991b1b; color: #fecaca; }}
  input, textarea {{ width: 100%; box-sizing: border-box; background: #0f172a; color: #f8fafc; border: 1px solid #475569; border-radius: 6px; padding: 8px 10px; font-family: monospace; font-size: 13px; }}
  button {{ background: #0c66e4; color: white; border: none; border-radius: 6px; padding: 8px 14px; font-weight: 600; cursor: pointer; }}
  pre {{ background: #020617; border: 1px solid #1e293b; border-radius: 8px; padding: 12px; overflow: auto; font-size: 12px; max-height: 360px; }}
</style>
</head>
<body>
<header>
  <div>
    <strong>Compasify REST API v1</strong> <span class="badge">OpenAPI 3.1.0</span>
  </div>
  <div>
    <a href="/api/v1/openapi.json" style="color:#60a5fa;font-size:13px;margin-right:16px;">openapi.json</a>
    <a href="/your-work" style="color:#94a3b8;font-size:13px;">Back to Compasify</a>
  </div>
</header>
<main>
  <div class="card">
    <h3 style="margin-top:0;">Interactive API Explorer</h3>
    <label style="font-size:12px;color:#94a3b8;">Bearer Token (Personal API Token)</label>
    <input id="token" placeholder="Paste your personal API token..." style="margin:6px 0 12px;" />
    <div id="endpoints"></div>
  </div>
  <div class="card">
    <h3 style="margin-top:0;">Response</h3>
    <pre id="out">Click "Try" on any endpoint above to test a live request.</pre>
  </div>
  <div class="card">
    <h3 style="margin-top:0;">OpenAPI 3.1 Specification</h3>
    <pre id="spec">{spec_json}</pre>
  </div>
</main>
<script>
const spec = {spec_json};
const container = document.getElementById('endpoints');
const out = document.getElementById('out');
for (const [path, ops] of Object.entries(spec.paths || {{}})) {{
  for (const [method, meta] of Object.entries(ops)) {{
    const row = document.createElement('div');
    row.style = 'display:flex;align-items:center;justify-content:space-between;padding:8px 0;border-bottom:1px solid #334155;gap:12px;';
    const upper = method.toUpperCase();
    row.innerHTML = '<div><span class="method ' + upper + '">' + upper + '</span><code>/api/v1' + path + '</code> <span style="color:#94a3b8;font-size:13px;margin-left:8px;">' + (meta.summary || '') + '</span></div>';
    const btn = document.createElement('button');
    btn.textContent = 'Try';
    btn.onclick = async () => {{
      const resolvedPath = path.replace(/\{{([^}}]+)\}}/g, (_, k) => prompt('Enter value for ' + k, k === 'key' ? 'KAN-1' : '1') || '1');
      const token = document.getElementById('token').value.trim();
      const headers = {{ 'Accept': 'application/json' }};
      if (token) headers['Authorization'] = 'Bearer ' + token;
      let body;
      if (upper === 'POST' || upper === 'PATCH') {{
        const raw = prompt('JSON request body:', '{{}}');
        if (raw === null) return;
        headers['Content-Type'] = 'application/json';
        body = raw;
      }}
      const res = await fetch('/api/v1' + resolvedPath, {{ method: upper, headers, body }});
      const text = await res.text();
      out.textContent = 'HTTP ' + res.status + '\n' + text;
    }};
    row.appendChild(btn);
    container.appendChild(row);
  }}
}}
</script>
</body>
</html>"#
    );

    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response()
}
