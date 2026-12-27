//! Small helpers for writing SVG, and the filter for SVG that people and assistants bring along.

use std::fmt::Write;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

/// A number with at most two decimals and no needless zeros.
pub fn num(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == 0.0 || !rounded.is_finite() {
        return "0".to_owned();
    }
    let mut text = format!("{rounded:.2}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`.
pub fn is_color(color: &str) -> bool {
    color
        .strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 3 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Red, green, blue and opacity from 0 to 1.
pub fn rgba(color: &str) -> Option<[f64; 4]> {
    if !is_color(color) {
        return None;
    }
    let hex = &color[1..];
    let part = |from: usize, len: usize| {
        let value = u8::from_str_radix(&hex[from..from + len], 16).unwrap_or_default();
        f64::from(if len == 1 { value * 17 } else { value }) / 255.0
    };
    Some(if hex.len() == 3 {
        [part(0, 1), part(1, 1), part(2, 1), 1.0]
    } else {
        let alpha = if hex.len() == 8 { part(6, 2) } else { 1.0 };
        [part(0, 2), part(2, 2), part(4, 2), alpha]
    })
}

pub fn hex([r, g, b]: [f64; 3]) -> String {
    let byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b))
}

/// `color` moved towards white (positive) or black (negative) by `amount` from 0 to 1.
pub fn shade(color: &str, amount: f64) -> String {
    let [r, g, b, _] = rgba(color).unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let target = if amount > 0.0 { 1.0 } else { 0.0 };
    hex([r, g, b].map(|value| value + (target - value) * amount.abs()))
}

/// No `use`: a few nested copies can grow into millions of shapes.
const TAGS: &[&str] = &[
    "svg",
    "g",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "defs",
    "linearGradient",
    "radialGradient",
    "stop",
    "clipPath",
    "mask",
    "title",
];

const ATTRIBUTES: &[&str] = &[
    "id",
    "d",
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "fx",
    "fy",
    "width",
    "height",
    "points",
    "transform",
    "viewBox",
    "preserveAspectRatio",
    "fill",
    "fill-opacity",
    "fill-rule",
    "clip-rule",
    "clip-path",
    "mask",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-miterlimit",
    "stroke-opacity",
    "opacity",
    "offset",
    "stop-color",
    "stop-opacity",
    "gradientUnits",
    "gradientTransform",
    "spreadMethod",
    "clipPathUnits",
    "maskUnits",
    "maskContentUnits",
    "color",
    "href",
];

pub const MAX_SVG_BYTES: usize = 200_000;

/// Keeps only shapes and paint, and writes them again, so nothing that could run, load or style
/// something else is ever stored.
pub fn clean(source: &str) -> Result<String, String> {
    if source.len() > MAX_SVG_BYTES {
        return Err(format!("The SVG is larger than {} KB.", MAX_SVG_BYTES / 1000));
    }
    let mut reader = Reader::from_str(source.trim());
    let mut out = String::with_capacity(source.len());
    let mut open: Vec<String> = Vec::new();
    // Counts the open tags inside a dropped one.
    let mut dropped = 0usize;
    let mut seen_root = false;
    loop {
        let event = reader
            .read_event()
            .map_err(|error| format!("The SVG is not valid XML: {error}"))?;
        match event {
            Event::Start(tag) if dropped > 0 => {
                let _ = tag;
                dropped += 1;
            }
            Event::End(_) if dropped > 0 => dropped -= 1,
            Event::Start(tag) => match write_tag(&tag, &mut out, !seen_root)? {
                Some(name) => {
                    out.push('>');
                    open.push(name);
                    seen_root = true;
                }
                None => dropped = 1,
            },
            Event::Empty(tag) if dropped == 0 => {
                if write_tag(&tag, &mut out, !seen_root)?.is_some() {
                    out.push_str("/>");
                    seen_root = true;
                }
            }
            Event::End(_) => {
                if let Some(name) = open.pop() {
                    let _ = write!(out, "</{name}>");
                }
            }
            Event::DocType(_) => return Err("The SVG must not have a DOCTYPE.".to_owned()),
            Event::Eof => break,
            _ => {}
        }
    }
    if !seen_root || !open.is_empty() {
        return Err("The SVG must be one complete <svg> element.".to_owned());
    }
    Ok(out)
}

fn write_tag(tag: &BytesStart<'_>, out: &mut String, is_root: bool) -> Result<Option<String>, String> {
    let name = tag.local_name().as_ref().to_owned();
    if is_root && name != "svg" {
        return Err("The SVG must start with an <svg> element.".to_owned());
    }
    if !TAGS.contains(&name.as_str()) {
        return Ok(None);
    }
    let mut attributes: Vec<(String, String)> = Vec::new();
    for attribute in tag.attributes().flatten() {
        let key = attribute.key.local_name().as_ref().to_owned();
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|error| format!("The SVG has an attribute that cannot be read: {error}"))?
            .into_owned();
        if key == "style" {
            for (key, value) in value.split(';').filter_map(|rule| rule.split_once(':')) {
                attributes.push((key.trim().to_owned(), value.trim().to_owned()));
            }
        } else {
            attributes.push((key, value));
        }
    }
    if is_root && !attributes.iter().any(|(key, _)| key == "viewBox") {
        let side = |wanted: &str| {
            attributes
                .iter()
                .find(|(key, _)| key == wanted)
                .and_then(|(_, value)| value.trim_end_matches("px").parse::<f64>().ok())
        };
        let (Some(w), Some(h)) = (side("width"), side("height")) else {
            return Err("The <svg> element needs a viewBox.".to_owned());
        };
        attributes.push(("viewBox".to_owned(), format!("0 0 {w} {h}")));
    }
    let _ = write!(out, "<{name}");
    for (index, (key, value)) in attributes.iter().enumerate() {
        let safe = ATTRIBUTES.contains(&key.as_str())
            && !(is_root && matches!(key.as_str(), "width" | "height" | "x" | "y"))
            && is_safe_value(key, value);
        // The last rule wins, as a style does over an attribute.
        if safe && !attributes[index + 1..].iter().any(|(later, _)| later == key) {
            let _ = write!(out, " {key}=\"{}\"", escape(value));
        }
    }
    Ok(Some(name))
}

fn is_safe_value(key: &str, value: &str) -> bool {
    if key == "href" {
        return value.starts_with('#');
    }
    // These may name anything a style sheet can load, in more ways than `url()`.
    if matches!(key, "mask" | "clip-path") {
        let id = value
            .trim()
            .strip_prefix("url(#")
            .and_then(|rest| rest.strip_suffix(')'));
        return value.trim() == "none"
            || id.is_some_and(|id| !id.contains(|c: char| c.is_whitespace() || "()\\,\"'".contains(c)));
    }
    let lower = value.to_ascii_lowercase();
    !lower.contains('\\')
        && !lower.contains("javascript:")
        && !lower.contains("expression(")
        && lower
            .match_indices("url(")
            .all(|(at, _)| lower[at + 4..].trim_start_matches(['"', '\'', ' ']).starts_with('#'))
}

/// The viewBox of a cleaned SVG: left, top, width, height.
pub fn view_box(svg: &str) -> Option<[f64; 4]> {
    let from = svg.find("viewBox=\"")? + 9;
    let raw = &svg[from..from + svg[from..].find('"')?];
    let values: Vec<f64> = raw
        .split([' ', ','])
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect();
    let values: [f64; 4] = values.try_into().ok()?;
    (values[2] > 0.0 && values[3] > 0.0).then_some(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        assert_eq!(num(1.005), "1");
        assert_eq!(num(-0.001), "0");
        assert_eq!(num(12.5), "12.5");
        assert_eq!(num(f64::NAN), "0");
    }

    #[test]
    fn only_drawing_survives() {
        let cleaned = clean(
            r##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="24" height="12" onload="alert(1)">
            <script>alert(1)</script><foreignObject><body><img src="x" onerror="alert(1)"/></body></foreignObject>
            <style>*{}</style><image href="https://example.org/x.png"/><a href="javascript:alert(1)"><path d="M0 0"/></a>
            <g style="fill:#ff0000;background:url(https://x)"><path d="M0 0h1" fill="url(#a)" stroke="url(https://x)"/></g>
            <linearGradient id="b" xlink:href="#a"/><linearGradient id="c" href="https://x#a"/></svg>"##,
        )
        .unwrap();
        for bad in [
            "script",
            "onload",
            "alert",
            "foreignObject",
            "style",
            "https",
            "image",
            "xmlns",
        ] {
            assert!(!cleaned.contains(bad), "{bad}: {cleaned}");
        }
        assert!(cleaned.starts_with(r#"<svg viewBox="0 0 24 12">"#), "{cleaned}");
        assert!(cleaned.contains(r##"<g fill="#ff0000">"##));
        assert!(cleaned.contains(r##"fill="url(#a)""##));
        assert!(cleaned.contains(r##"<linearGradient id="b" href="#a"/>"##));
        assert_eq!(view_box(&cleaned), Some([0.0, 0.0, 24.0, 12.0]));
        assert_eq!(clean(&cleaned).unwrap(), cleaned);
    }

    #[test]
    fn broken_or_foreign_documents_are_refused() {
        assert!(clean("<html></html>").is_err());
        assert!(clean("<svg viewBox='0 0 1 1'><g></svg>").is_err());
        assert!(clean("<svg><path/></svg>").is_err());
        assert!(clean("hello").is_err());
    }
}
