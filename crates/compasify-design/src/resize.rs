use crate::fonts::Fonts;
use crate::model::{Document, Element, Kind, MAX_SIDE};
use crate::ops::join;
use crate::tidy::tidy_element;

/// Moves a design to another paper size. What covered the page still covers it, and everything else
/// keeps its proportions and its place relative to the edges.
pub fn resize(document: &mut Document, width: f64, height: f64, fonts: &Fonts) -> Result<(), String> {
    for side in [width, height] {
        if !(side.is_finite() && (16.0..=MAX_SIDE).contains(&side)) {
            return Err(format!("A page side must be from 16 to {MAX_SIDE} pixels."));
        }
    }
    for index in 0..document.pages.len() {
        let old = document.size_of(&document.pages[index]);
        let page = &mut document.pages[index];
        page.width = None;
        page.height = None;
        fit(&mut page.elements, old, (width, height), fonts)?;
    }
    document.width = width;
    document.height = height;
    Ok(())
}

fn fit(elements: &mut [Element], old: (f64, f64), new: (f64, f64), fonts: &Fonts) -> Result<(), String> {
    let scale = (new.0 / old.0).min(new.1 / old.1);
    let stretch = (new.0 / old.0, new.1 / old.1);
    // Members of a group keep their distances, so the group is placed as one box.
    let boxes: Vec<[f64; 4]> = elements
        .iter()
        .map(|element| match &element.group {
            Some(group) => elements
                .iter()
                .filter(|other| other.group.as_ref() == Some(group))
                .map(Element::bounds)
                .reduce(join)
                .unwrap_or_else(|| element.bounds()),
            None => element.bounds(),
        })
        .collect();
    for (element, around) in elements.iter_mut().zip(boxes) {
        let is_plain = element.rotation == 0.0 && element.group.is_none();
        let is_panel = match element.kind {
            Kind::Image => element.shape.is_none(),
            Kind::Shape => matches!(element.shape.as_deref(), None | Some("rect")),
            _ => false,
        };
        let covers = |from: f64, size: f64, page: f64| from <= 1.0 && from + size >= page - 1.0;
        if is_plain && is_panel && (covers(element.x, element.w, old.0) || covers(element.y, element.h, old.1)) {
            element.x *= stretch.0;
            element.w *= stretch.0;
            element.y *= stretch.1;
            element.h *= stretch.1;
        } else {
            // Whichever edge is closer leads, so what was lined up at a margin still is.
            let (left, right) = (around[0], old.0 - around[2]);
            let is_wide = element.w > old.0 * 0.6 && (left - right).abs() < old.0 * 0.1;
            let reflows = match element.kind {
                Kind::Text => element.curve.is_none(),
                Kind::Line => element.route.unwrap_or_default() == crate::model::Route::Straight,
                Kind::Table | Kind::Chart => true,
                _ => is_panel,
            };
            let anchor = if (left - right).abs() < old.0 * 0.04 {
                f64::midpoint(around[0], around[2])
            } else if left < right {
                around[0]
            } else {
                around[2]
            };
            let middle = f64::midpoint(around[1], around[3]);
            element.y = middle * stretch.1 + (element.y - middle) * scale;
            element.h *= scale;
            if is_plain && is_wide && reflows {
                element.x *= stretch.0;
                element.w *= stretch.0;
            } else {
                element.x = anchor * stretch.0 + (element.x - anchor) * scale;
                element.w *= scale;
            }
        }
        scale_look(element, scale);
        tidy_element(element, fonts)?;
    }
    Ok(())
}

fn scale_look(element: &mut Element, scale: f64) {
    let scaled = |value: &mut Option<f64>| {
        if let Some(value) = value {
            *value *= scale;
        }
    };
    let has_text = matches!(element.kind, Kind::Text | Kind::Table) || element.runs.is_some();
    if has_text {
        // A size that was left out has to be written down before it can change.
        element.size = Some(element.size.unwrap_or(crate::text::DEFAULT_SIZE));
    }
    scaled(&mut element.size);
    scaled(&mut element.padding);
    if element.shape.as_deref() != Some("ring") {
        scaled(&mut element.radius);
    }
    if let Some(stroke) = &mut element.stroke {
        stroke.width *= scale;
    }
    if let Some(shadow) = &mut element.shadow {
        shadow.x *= scale;
        shadow.y *= scale;
        shadow.blur *= scale;
    }
    for run in element.runs.iter_mut().flatten() {
        scaled(&mut run.size);
    }
}
