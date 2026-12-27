//! Checks what was written and fills in what was left out, so every stored design can be drawn.

use crate::fonts::Fonts;
use crate::model::{Document, Element, Fill, Kind, MAX_ELEMENTS_PER_PAGE, MAX_PAGES, MAX_SIDE, Page, Run, Stroke};
use crate::render::{is_curved, table_grid, text_of};
use crate::svg::{clean, is_color, view_box};
use crate::{shapes, svg};

const MAX_TEXT_CHARS: usize = 50_000;
const MAX_PATH_BYTES: usize = 200_000;
const MAX_CELLS: usize = 2_000;
const MAX_VALUES: usize = 1_000;
const MAX_VALUE: f64 = 1e15;
const MAX_LABEL_CHARS: usize = 200;

type Checked = Result<(), String>;

fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn within(name: &str, value: &mut f64, low: f64, high: f64) -> Checked {
    if !value.is_finite() || *value < low || *value > high {
        return Err(format!("`{name}` must be from {low} to {high}."));
    }
    Ok(())
}

fn maybe_within(name: &str, value: &mut Option<f64>, low: f64, high: f64) -> Checked {
    value.as_mut().map_or(Ok(()), |value| within(name, value, low, high))
}

fn color(name: &str, value: &str) -> Checked {
    if is_color(value) {
        return Ok(());
    }
    Err(format!(
        "`{name}` must be a color like #1d4ed8 or #1d4ed880, not \"{value}\"."
    ))
}

fn maybe_color(name: &str, value: Option<&String>) -> Checked {
    value.map_or(Ok(()), |value| color(name, value))
}

fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn asset(name: &str, source: &str) -> Checked {
    let id = source.strip_prefix("asset:").unwrap_or_default();
    if id.parse::<u64>().is_ok() {
        return Ok(());
    }
    Err(format!(
        "`{name}` must be \"asset:ID\" of an image that was added to this page, not \"{source}\"."
    ))
}

fn fill(name: &str, value: Option<&mut Fill>) -> Checked {
    match value {
        None => Ok(()),
        Some(Fill::Color(value)) => color(name, value),
        Some(Fill::Image(image)) => {
            maybe_within("opacity", &mut image.opacity, 0.0, 1.0)?;
            asset(name, &image.image)
        }
        Some(Fill::Gradient(gradient)) => {
            if !(2..=12).contains(&gradient.stops.len()) {
                return Err(format!("The gradient of `{name}` needs 2 to 12 stops."));
            }
            within("angle", &mut gradient.angle, -360.0, 360.0)?;
            for stop in &mut gradient.stops {
                color("stops.color", &stop.color)?;
                within("stops.at", &mut stop.at, 0.0, 1.0)?;
            }
            Ok(())
        }
    }
}

fn stroke(value: Option<&mut Stroke>) -> Checked {
    let Some(stroke) = value else { return Ok(()) };
    color("stroke.color", &stroke.color)?;
    within("stroke.width", &mut stroke.width, 0.0, 500.0)
}

fn weight(value: Option<u16>) -> Checked {
    if value.is_some_and(|weight| !(100..=900).contains(&weight)) {
        return Err("`weight` must be from 100 to 900.".to_owned());
    }
    Ok(())
}

pub fn tidy_document(document: &mut Document) -> Checked {
    within("width", &mut document.width, 16.0, MAX_SIDE)?;
    within("height", &mut document.height, 16.0, MAX_SIDE)?;
    within("bleed", &mut document.bleed, 0.0, 200.0)?;
    if document.palette.len() > 40 {
        return Err("A palette holds up to 40 colors.".to_owned());
    }
    for value in &document.palette {
        color("palette", value)?;
    }
    if document.pages.is_empty() || document.pages.len() > MAX_PAGES {
        return Err(format!("A design has 1 to {MAX_PAGES} pages."));
    }
    if document
        .pages
        .iter()
        .any(|page| page.elements.len() > MAX_ELEMENTS_PER_PAGE)
    {
        return Err(format!("A page holds up to {MAX_ELEMENTS_PER_PAGE} elements."));
    }
    // Lining up and spreading move elements without looking at them again.
    for element in document.pages.iter_mut().flat_map(|page| &mut page.elements) {
        within("x", &mut element.x, -MAX_SIDE * 2.0, MAX_SIDE * 2.0)?;
        within("y", &mut element.y, -MAX_SIDE * 2.0, MAX_SIDE * 2.0)?;
    }
    Ok(())
}

pub fn tidy_page(page: &mut Page) -> Checked {
    if !is_id(&page.id) {
        return Err("The id of a page may use letters, digits, - and _.".to_owned());
    }
    maybe_within("width", &mut page.width, 16.0, MAX_SIDE)?;
    maybe_within("height", &mut page.height, 16.0, MAX_SIDE)?;
    if page.name.chars().count() > 200 || page.notes.chars().count() > MAX_TEXT_CHARS {
        return Err("The name or the notes of the page are too long.".to_owned());
    }
    fill("background", page.background.as_mut())
}

pub fn tidy_element(element: &mut Element, fonts: &Fonts) -> Checked {
    if !is_id(&element.id) || element.group.as_deref().is_some_and(|group| !is_id(group)) {
        return Err("Ids and groups may use letters, digits, - and _.".to_owned());
    }
    from_ends(element)?;
    if let Some(text) = element.text.take()
        && element.runs.is_none()
    {
        element.runs = Some(vec![Run { text, ..Run::default() }]);
    }
    check_values(element)?;
    match element.kind {
        Kind::Svg => {
            let source = element.svg.as_deref().ok_or("An svg element needs `svg`.")?;
            element.svg = Some(clean(source)?);
        }
        Kind::Path if element.d.is_none() || element.view.is_none() => {
            return Err("A path element needs `d` and `view`, the width and height `d` is drawn in.".to_owned());
        }
        Kind::Chart if element.series.is_none() => {
            return Err("A chart needs `series`, a list of {\"name\", \"values\"}.".to_owned());
        }
        Kind::Table if element.rows.as_ref().is_none_or(Vec::is_empty) => {
            return Err("A table needs `rows`, a list of lists of cells.".to_owned());
        }
        Kind::Qr if element.value.as_ref().is_none_or(String::is_empty) => {
            return Err("A qr element needs `value`, what the code opens or says.".to_owned());
        }
        Kind::Text if element.runs.is_none() => return Err("A text element needs `text` or `runs`.".to_owned()),
        _ => {}
    }
    size(element, fonts);
    for (name, value) in [("x", &mut element.x), ("y", &mut element.y)] {
        within(name, value, -MAX_SIDE * 2.0, MAX_SIDE * 2.0)?;
        *value = round(*value);
    }
    for (name, value) in [("w", &mut element.w), ("h", &mut element.h)] {
        within(name, value, 0.0, MAX_SIDE * 2.0)?;
        *value = round(*value).max(1.0);
    }
    Ok(())
}

/// A line given by its two ends becomes a box with a rotation, like everything else.
fn from_ends(element: &mut Element) -> Checked {
    let (from, to) = (element.from.take(), element.to.take());
    let (Some([x1, y1]), Some([x2, y2])) = (from, to) else {
        return if from.is_some() || to.is_some() {
            Err("Give both `from` and `to`.".to_owned())
        } else {
            Ok(())
        };
    };
    if element.kind != Kind::Line {
        return Err("Only lines have `from` and `to`.".to_owned());
    }
    if element.route.unwrap_or_default() == crate::model::Route::Straight {
        let (dx, dy) = (x2 - x1, y2 - y1);
        element.w = dx.hypot(dy).max(1.0);
        element.h = line_height(element);
        element.x = f64::midpoint(x1, x2) - element.w / 2.0;
        element.y = f64::midpoint(y1, y2) - element.h / 2.0;
        element.rotation = round(dy.atan2(dx).to_degrees());
    } else {
        (element.x, element.w, element.flip_x) = (x1.min(x2), (x2 - x1).abs().max(1.0), x2 < x1);
        (element.y, element.h, element.flip_y) = (y1.min(y2), (y2 - y1).abs().max(1.0), y2 < y1);
        element.rotation = 0.0;
    }
    Ok(())
}

/// Tall enough to be grabbed and to hold the heads.
fn line_height(element: &Element) -> f64 {
    element.stroke.as_ref().map_or(2.0, |stroke| stroke.width) * 2.0 + 8.0
}

fn check_values(element: &mut Element) -> Checked {
    if !element.rotation.is_finite() {
        return Err("`rotation` must be a number of degrees.".to_owned());
    }
    element.rotation = round(element.rotation.rem_euclid(360.0));
    if element.name.as_ref().is_some_and(|name| name.chars().count() > 200) {
        return Err("`name` is too long.".to_owned());
    }
    if let Some(link) = &element.link {
        let safe = ["https://", "http://", "mailto:", "tel:"]
            .iter()
            .any(|start| link.starts_with(start));
        if !safe || link.len() > 2_000 {
            return Err("`link` must start with https://, http://, mailto: or tel:.".to_owned());
        }
    }
    maybe_within("opacity", &mut element.opacity, 0.0, 1.0)?;
    maybe_within("radius", &mut element.radius, 0.0, MAX_SIDE)?;
    maybe_within("size", &mut element.size, 1.0, 2_000.0)?;
    maybe_within("line_height", &mut element.line_height, 0.5, 5.0)?;
    maybe_within("letter_spacing", &mut element.letter_spacing, -0.3, 3.0)?;
    maybe_within("padding", &mut element.padding, 0.0, 2_000.0)?;
    maybe_within("curve", &mut element.curve, -100.0, 100.0)?;
    maybe_within("ratio", &mut element.ratio, 0.001, 1_000.0)?;
    weight(element.weight)?;
    fill("fill", element.fill.as_mut())?;
    stroke(element.stroke.as_mut())?;
    maybe_color("color", element.color.as_ref())?;
    if let Some(shadow) = &mut element.shadow {
        color("shadow.color", &shadow.color)?;
        within("shadow.blur", &mut shadow.blur, 0.0, 500.0)?;
        within("shadow.x", &mut shadow.x, -2_000.0, 2_000.0)?;
        within("shadow.y", &mut shadow.y, -2_000.0, 2_000.0)?;
    }
    if let Some(effect) = &mut element.effect {
        maybe_color("effect.color", effect.color.as_ref())?;
        maybe_within("effect.amount", &mut effect.amount, 0.0, 100.0)?;
        maybe_within("effect.direction", &mut effect.direction, -360.0, 360.0)?;
    }
    if let Some(shape) = &element.shape
        && !shapes::exists(shape)
    {
        return Err(format!(
            "There is no shape \"{shape}\". Use one of: {}.",
            shapes::names().collect::<Vec<_>>().join(", ")
        ));
    }
    if let Some(runs) = &mut element.runs {
        if runs.iter().map(|run| run.text.chars().count()).sum::<usize>() > MAX_TEXT_CHARS {
            return Err(format!("A text holds up to {MAX_TEXT_CHARS} characters."));
        }
        for run in runs {
            maybe_within("size", &mut run.size, 1.0, 2_000.0)?;
            weight(run.weight)?;
            maybe_color("color", run.color.as_ref())?;
        }
    }
    check_drawing(element)?;
    check_photo(element)?;
    check_data(element)
}

fn check_drawing(element: &mut Element) -> Checked {
    if let Some(d) = &element.d {
        let allowed = |b: u8| b"MmLlHhVvCcSsQqTtAaZz0123456789 ,.+-eE\n".contains(&b);
        if d.len() > MAX_PATH_BYTES || !d.trim_start().starts_with(['M', 'm']) || !d.bytes().all(allowed) {
            return Err("`d` must be SVG path data that starts with M.".to_owned());
        }
    }
    if element
        .view
        .is_some_and(|view| view.iter().any(|side| !(*side >= 0.001 && *side <= 1e6)))
    {
        return Err("`view` must be a width and a height above zero.".to_owned());
    }
    for (from, to) in element.colors.iter().flatten() {
        color("colors", to)?;
        if from.len() > 64 || from.contains(['"', '<', '>', '&']) {
            return Err("`colors` must name colors of the drawing.".to_owned());
        }
    }
    Ok(())
}

fn check_photo(element: &mut Element) -> Checked {
    if element.src.as_deref() == Some("") {
        element.src = None;
    }
    if let Some(source) = &element.src {
        asset("src", source)?;
    }
    if let Some(crop) = &mut element.crop {
        within("crop.x", &mut crop.x, 0.0, 1.0)?;
        within("crop.y", &mut crop.y, 0.0, 1.0)?;
        within("crop.zoom", &mut crop.zoom, 1.0, 20.0)?;
    }
    if let Some(filter) = &mut element.filter {
        for (name, value) in [
            ("filter.brightness", &mut filter.brightness),
            ("filter.contrast", &mut filter.contrast),
            ("filter.saturation", &mut filter.saturation),
            ("filter.warmth", &mut filter.warmth),
            ("filter.tint", &mut filter.tint),
        ] {
            within(name, value, -100.0, 100.0)?;
        }
        for (name, value) in [
            ("filter.fade", &mut filter.fade),
            ("filter.blur", &mut filter.blur),
            ("filter.vignette", &mut filter.vignette),
            ("filter.sepia", &mut filter.sepia),
        ] {
            within(name, value, 0.0, 100.0)?;
        }
        for value in filter.duotone.iter().flatten() {
            color("filter.duotone", value)?;
        }
    }
    Ok(())
}

fn check_data(element: &mut Element) -> Checked {
    if let Some(rows) = &element.rows {
        if rows.iter().map(Vec::len).sum::<usize>() > MAX_CELLS {
            return Err(format!("A table holds up to {MAX_CELLS} cells."));
        }
        let chars: usize = rows.iter().flatten().map(|cell| cell.text.chars().count()).sum();
        if chars > MAX_TEXT_CHARS {
            return Err(format!("A table holds up to {MAX_TEXT_CHARS} characters."));
        }
        for cell in rows.iter().flatten() {
            maybe_color("rows.fill", cell.fill.as_ref())?;
            maybe_color("rows.color", cell.color.as_ref())?;
            weight(cell.weight)?;
        }
    }
    if element
        .columns
        .iter()
        .flatten()
        .any(|width| !(*width >= 0.001 && *width <= 1e6))
    {
        return Err("`columns` must be relative widths above zero.".to_owned());
    }
    for (name, value) in [
        ("header_fill", &element.header_fill),
        ("header_color", &element.header_color),
        ("stripe", &element.stripe),
    ] {
        maybe_color(name, value.as_ref())?;
    }
    for value in element.palette.iter().flatten() {
        color("palette", value)?;
    }
    if let Some(series) = &element.series {
        if series.len() > 50 || series.iter().any(|series| series.values.len() > MAX_VALUES) {
            return Err(format!("A chart holds up to 50 series of {MAX_VALUES} values."));
        }
        let is_too_large = |value: &f64| !value.is_finite() || value.abs() > MAX_VALUE;
        if series.iter().flat_map(|series| &series.values).any(is_too_large) {
            return Err("The values of a chart must be numbers up to 1e15.".to_owned());
        }
        for series in series {
            maybe_color("series.color", series.color.as_ref())?;
        }
    }
    let names = element.series.iter().flatten().map(|series| series.name.as_str());
    let labels = element.labels.iter().flatten().map(String::as_str);
    if element.labels.as_ref().is_some_and(|labels| labels.len() > MAX_VALUES)
        || labels.chain(names).any(|label| label.chars().count() > MAX_LABEL_CHARS)
    {
        return Err(format!(
            "A chart holds up to {MAX_VALUES} labels of {MAX_LABEL_CHARS} characters."
        ));
    }
    if element.value.as_ref().is_some_and(|value| value.len() > 1_500) {
        return Err("`value` is too long for a QR code.".to_owned());
    }
    Ok(())
}

/// Gives a size to what has none, and keeps texts and tables as tall as their content.
fn size(element: &mut Element, fonts: &Fonts) {
    let (w, h, ratio) = match element.kind {
        Kind::Text => return text_size(element, fonts),
        Kind::Table => {
            if element.w <= 0.0 {
                element.w = 500.0;
            }
            let (_, rows) = table_grid(element, fonts);
            element.h = rows.iter().sum();
            return;
        }
        Kind::Line if element.route.unwrap_or_default() == crate::model::Route::Straight => {
            if element.w <= 0.0 {
                element.w = 200.0;
            }
            let height = line_height(element);
            // The line stays where it is when it gets thicker.
            if element.h > 0.0 {
                element.y += (element.h - height) / 2.0;
            }
            element.h = height;
            return;
        }
        Kind::Shape | Kind::Line => (200.0, 200.0, None),
        Kind::Image => (300.0, 300.0, element.ratio),
        Kind::Svg => {
            let ratio = element.svg.as_deref().and_then(view_box).map(|[_, _, w, h]| w / h);
            (120.0, 120.0, ratio)
        }
        Kind::Path => {
            let [vw, vh] = element.view.unwrap_or([200.0, 200.0]);
            (vw, vh, Some(vw / vh))
        }
        Kind::Chart => (420.0, 280.0, None),
        Kind::Qr => (160.0, 160.0, Some(1.0)),
    };
    // One missing side follows from the other when the content has a shape of its own.
    match (element.w > 0.0, element.h > 0.0) {
        (true, true) => {}
        (true, false) => element.h = ratio.map_or(h, |ratio| element.w / ratio),
        (false, true) => element.w = ratio.map_or(w, |ratio| element.h * ratio),
        (false, false) => {
            element.w = w;
            element.h = ratio.map_or(h, |ratio| w / ratio);
        }
    }
}

fn text_size(element: &mut Element, fonts: &Fonts) {
    if element.w <= 0.0 {
        if let Some((laid, ..)) = text_of(element, fonts) {
            element.w = (laid.width * 100.0).ceil() / 100.0;
        }
        element.w = element.w.max(1.0);
    }
    let Some((laid, ..)) = text_of(element, fonts) else {
        return;
    };
    element.h = if is_curved(element) {
        laid.curved_height(element.curve.unwrap_or_default())
    } else {
        laid.height
    };
}

/// The size in pixels of a PNG, JPEG, GIF or WebP file, read from its first bytes.
pub fn image_size(bytes: &[u8]) -> Option<(f64, f64)> {
    let be16 = |at: usize| Some(f64::from(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?)));
    let be32 = |at: usize| Some(f64::from(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?)));
    let le16 = |at: usize| Some(f64::from(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?)));
    let le24 = |at: usize| {
        let part = bytes.get(at..at + 3)?;
        Some(f64::from(u32::from_le_bytes([part[0], part[1], part[2], 0])))
    };
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be32(16)?, be32(20)?));
    }
    if bytes.starts_with(b"GIF8") {
        return Some((le16(6)?, le16(8)?));
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return match bytes.get(12..16)? {
            b"VP8X" => Some((le24(24)? + 1.0, le24(27)? + 1.0)),
            b"VP8L" => {
                let bits = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
                Some((f64::from(bits & 0x3fff) + 1.0, f64::from((bits >> 14) & 0x3fff) + 1.0))
            }
            _ => Some((
                f64::from(le16(26)? as u16 & 0x3fff),
                f64::from(le16(28)? as u16 & 0x3fff),
            )),
        };
    }
    if bytes.starts_with(&[0xff, 0xd8]) {
        let mut at = 2;
        let mut turned = false;
        while let Some(&[0xff, marker]) = bytes.get(at..at + 2) {
            let length = be16(at + 2)? as usize;
            if marker == 0xe1 {
                turned = is_turned(bytes.get(at + 4..at + 2 + length)?);
            }
            // The frame header holds the size; C4, C8 and CC are other tables in the same range.
            if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                let (h, w) = (be16(at + 5)?, be16(at + 7)?);
                return Some(if turned { (h, w) } else { (w, h) });
            }
            at += 2 + length;
        }
    }
    let head = std::str::from_utf8(bytes.get(..bytes.len().min(4096))?).ok()?;
    head.contains("<svg")
        .then(|| svg::view_box(head))
        .flatten()
        .map(|[_, _, w, h]| (w, h))
}

/// Phones store upright photos lying on their side, with a note to turn them.
fn is_turned(exif: &[u8]) -> bool {
    let Some(tiff) = exif.strip_prefix(b"Exif\0\0") else {
        return false;
    };
    let little = tiff.starts_with(b"II");
    let read16 = |at: usize| {
        let part: [u8; 2] = tiff.get(at..at + 2)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(part)
        } else {
            u16::from_be_bytes(part)
        })
    };
    let read32 = |at: usize| {
        let part: [u8; 4] = tiff.get(at..at + 4)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(part)
        } else {
            u32::from_be_bytes(part)
        } as usize)
    };
    let orientation = || {
        let directory = read32(4)?;
        (0..usize::from(read16(directory)?))
            .map(|index| directory + 2 + index * 12)
            .find(|entry| read16(*entry) == Some(0x0112))
            .and_then(|entry| read16(entry + 8))
    };
    orientation().is_some_and(|orientation| orientation >= 5)
}
