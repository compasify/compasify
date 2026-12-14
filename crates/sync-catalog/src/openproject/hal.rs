//! HAL links are evidence only. Never open a URL supplied in a response.
use crate::{Failure, Reader, Result, hierarchy::guard};
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn check(v: &Value, kind: &str) -> Result<()> {
    guard(v)?;
    if v.get("visibility").is_some() || v.get("isConfidential").is_some_and(|v| v != false) {
        return Err(Failure::Permission);
    }
    if v["_type"] != kind {
        return Err(Failure::Unsupported);
    }
    Ok(())
}

pub(super) fn link(v: &Value, kind: &str) -> Result<i64> {
    guard(v)?;
    let id = v["href"]
        .as_str()
        .and_then(|s| s.strip_prefix(&format!("/api/v3/{kind}/")))
        .ok_or(Failure::Permission)?;
    id.parse::<i64>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == id)
        .ok_or(Failure::Invalid)
}

pub(super) fn entity(v: &Value, kind: &str, path: &str) -> Result<i64> {
    check(v, kind)?;
    let id = link(&v["_links"]["self"], path)?;
    if v["id"] != id {
        return Err(Failure::Inconsistent);
    }
    Ok(id)
}

pub(super) fn wp_ids(v: &Value) -> Result<Vec<i64>> {
    v.as_array()
        .ok_or(Failure::Permission)?
        .iter()
        .map(|x| link(x, "work_packages"))
        .collect()
}

pub(super) fn root(v: &Value) -> Result<bool> {
    guard(v)?;
    Ok(v.get("href") == Some(&Value::Null))
}

fn next(link: &Value, path: &str, offset: u64, size: u64, filters: &Value) -> Result<()> {
    let (target, query) = link["href"]
        .as_str()
        .and_then(|s| s.split_once('?'))
        .ok_or(Failure::Inconsistent)?;
    if target != path || query.contains('#') || link.get("templated").is_some_and(|x| x != false) {
        return Err(Failure::Inconsistent);
    }
    let mut args = BTreeMap::new();
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        if args.insert(k, v).is_some() {
            return Err(Failure::Inconsistent);
        }
    }
    if args.get("offset").is_none_or(|v| v.as_ref() != offset.to_string())
        || args.get("pageSize").is_none_or(|v| v.as_ref() != size.to_string())
        || args
            .get("filters")
            .is_some_and(|v| serde_json::to_string(filters).ok().as_deref() != Some(v.as_ref()))
    {
        return Err(Failure::Inconsistent);
    }
    Ok(())
}

/// One-based pages. The connector requests the next page using the original
/// scope, not the HAL link. A short page with outstanding rows is never final.
pub(super) async fn collect(reader: &mut Reader<'_>, path: &str, filters: Value, limit: u64) -> Result<Vec<Value>> {
    const SIZE: u64 = 20;
    let filter = filters.to_string();
    let mut out = Vec::new();
    let mut expected = None;
    let mut last = 0;
    for offset in 1..=limit {
        let page: Value = reader
            .get(
                path,
                &[
                    ("filters", &filter),
                    ("offset", &offset.to_string()),
                    ("pageSize", "20"),
                ],
            )
            .await?;
        check(&page, "Collection")?;
        let rows = page["_embedded"]["elements"].as_array().ok_or(Failure::Invalid)?;
        let total = page["total"].as_u64().ok_or(Failure::Invalid)?;
        if total > limit {
            return Err(Failure::Limit);
        }
        if expected.replace(total).is_some_and(|x| x != total)
            || page["offset"] != offset
            || page["pageSize"] != SIZE
            || page["count"] != rows.len()
            || rows.len() as u64 != total.saturating_sub(out.len() as u64).min(SIZE)
        {
            return Err(Failure::Inconsistent);
        }
        for row in rows {
            let id = row["id"].as_i64().ok_or(Failure::Invalid)?;
            if id <= last {
                return Err(Failure::Inconsistent);
            }
            last = id;
            out.push(row.clone());
        }
        let links = page["_links"].as_object().ok_or(Failure::Invalid)?;
        if links.contains_key("next") || links.contains_key("nextByCursor") {
            return Err(Failure::Unsupported);
        }
        if out.len() as u64 == total {
            if links.contains_key("nextByOffset") {
                return Err(Failure::Inconsistent);
            }
            return Ok(out);
        }
        next(
            links.get("nextByOffset").ok_or(Failure::Inconsistent)?,
            path,
            offset + 1,
            SIZE,
            &filters,
        )?;
    }
    Err(Failure::Limit)
}
