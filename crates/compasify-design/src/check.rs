//! Finds what a careful designer would fix, so an assistant can correct its own work.

use serde::Serialize;

use crate::fonts::Fonts;
use crate::model::{Document, Element, Fill, Kind, Page};
use crate::render::{is_curved, text_of};
use crate::svg::rgba;
use crate::text::{Base, layout};

/// More than anyone reads at once; the rest shows up when these are fixed.
const MAX_PROBLEMS: usize = 200;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Problem {
    /// The number of the page, counting from 1.
    pub page: usize,
    pub ids: Vec<String>,
    /// A fixed name for the sort of problem, for translations.
    pub kind: &'static str,
    pub problem: String,
}

/// How far two colors are apart in brightness, from 1 to 21, as WCAG measures it.
pub fn contrast(a: &str, b: &str) -> f64 {
    let light = |color: &str| {
        let [r, g, b, _] = rgba(color).unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let part = |value: f64| {
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b)
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn check(document: &Document, fonts: &Fonts) -> Vec<Problem> {
    // One page after the other, so a crowded design costs no more than what is reported.
    document
        .pages
        .iter()
        .enumerate()
        .flat_map(|(index, page)| {
            let mut found = Vec::new();
            check_page(
                document,
                page,
                fonts,
                &mut |ids: &[&Element], kind: &'static str, problem: String| {
                    found.push(Problem {
                        page: index + 1,
                        ids: ids.iter().map(|element| element.id.clone()).collect(),
                        kind,
                        problem,
                    });
                },
            );
            found
        })
        .take(MAX_PROBLEMS)
        .collect()
}

/// The box the letters really take, which is often smaller than the element.
fn ink(element: &Element, fonts: &Fonts) -> Option<[f64; 4]> {
    if !element.has_text() || element.rotation != 0.0 || is_curved(element) {
        return None;
    }
    let (laid, x, y) = text_of(element, fonts)?;
    let left = laid.lines.iter().map(|line| line.x).fold(f64::MAX, f64::min);
    let right = laid.lines.iter().map(|line| line.x + line.width).fold(0.0, f64::max);
    // Line spacing is empty; letters take about the middle three quarters.
    let trim = laid.lines.first().map_or(0.0, |line| line.height * 0.14);
    Some([
        element.x + x + left,
        element.y + y + trim,
        element.x + x + right,
        element.y + y + laid.height - trim,
    ])
}

/// The boxes of the single lines, as a short line leaves room next to it.
fn line_inks(element: &Element, fonts: &Fonts) -> Vec<[f64; 4]> {
    let Some((laid, x, y)) = text_of(element, fonts) else {
        return Vec::new();
    };
    let mut top = element.y + y;
    laid.lines
        .iter()
        .map(|line| {
            let from = top;
            top += line.height;
            let left = element.x + x + line.x;
            [
                left,
                from + line.height * 0.14,
                left + line.width,
                top - line.height * 0.14,
            ]
        })
        .collect()
}

fn check_page(
    document: &Document,
    page: &Page,
    fonts: &Fonts,
    report: &mut dyn FnMut(&[&Element], &'static str, String),
) {
    let (width, height) = document.size_of(page);
    let shown: Vec<&Element> = page.elements.iter().filter(|element| !element.hidden).collect();
    let mut inks: Vec<(usize, [f64; 4])> = Vec::new();
    for (index, element) in shown.iter().enumerate() {
        let [left, top, right, bottom] = element.bounds();
        if right <= 0.0 || bottom <= 0.0 || left >= width || top >= height {
            report(&[element], "outside", "Lies completely outside the page.".to_owned());
            continue;
        }
        if element.kind == Kind::Image && element.src.is_none() {
            report(&[element], "empty_frame", "Is an empty picture frame.".to_owned());
        }
        for family in element
            .font
            .iter()
            .chain(element.runs.iter().flatten().filter_map(|run| run.font.as_ref()))
        {
            if !fonts.has(family) {
                report(
                    &[element],
                    "font_missing",
                    format!("The font \"{family}\" is not available; the default font is shown."),
                );
            }
        }
        if element.kind == Kind::Table {
            check_table(element, fonts, report);
        }
        if !element.has_text() {
            continue;
        }
        let Some((laid, ..)) = text_of(element, fonts) else {
            continue;
        };
        if !laid.missing.is_empty() {
            let missing: String = laid.missing.iter().collect();
            report(
                &[element],
                "characters",
                format!("No font has these characters, so they are left out: {missing}"),
            );
        }
        if laid.cuts_words {
            report(
                &[element],
                "word_cut",
                "A word is too wide for the box and is cut in two. Use a smaller size or a wider box.".to_owned(),
            );
        }
        let size = Base::of(element).size;
        if size < 9.0 {
            report(&[element], "small_text", format!("The text is very small ({size} px)."));
        }
        if element.kind == Kind::Shape {
            let [_, inner_top, _, inner_bottom] =
                crate::shapes::text_margins(element.shape.as_deref().unwrap_or("rect"));
            if laid.height > element.h * (1.0 - inner_top - inner_bottom) + 1.0 {
                report(
                    &[element],
                    "text_overflow",
                    "The text is taller than its shape.".to_owned(),
                );
            }
        }
        let box_ = ink(element, fonts).unwrap_or([left, top, right, bottom]);
        if box_[0] < -1.0 || box_[1] < -1.0 || box_[2] > width + 1.0 || box_[3] > height + 1.0 {
            report(&[element], "off_page", "The text runs off the page.".to_owned());
        }
        check_contrast(element, &shown[..index], page, size, report);
        inks.push((index, box_));
    }

    let mut overlaps = 0;
    'texts: for (position, (first, a)) in inks.iter().enumerate() {
        for (second, b) in &inks[position + 1..] {
            let w = a[2].min(b[2]) - a[0].max(b[0]);
            let h = a[3].min(b[3]) - a[1].max(b[1]);
            let area = |r: &[f64; 4]| ((r[2] - r[0]) * (r[3] - r[1])).max(1.0);
            if w > 2.0 && h > 2.0 && w * h > area(a).min(area(b)) * 0.04 {
                report(
                    &[shown[*first], shown[*second]],
                    "texts_overlap",
                    "These texts overlap.".to_owned(),
                );
                overlaps += 1;
                if overlaps == MAX_PROBLEMS {
                    break 'texts;
                }
            }
        }
    }
    // A shape or photo laid over a text hides it.
    for (index, box_) in &inks {
        let hidden_by = shown[index + 1..].iter().find(|cover| {
            let [left, top, right, bottom] = cover.bounds();
            let is_solid = cover.opacity.unwrap_or(1.0) > 0.9
                && cover.blend.is_none()
                && match cover.kind {
                    Kind::Shape => is_opaque(cover.fill.as_ref()),
                    Kind::Image => true,
                    _ => false,
                };
            is_solid
                && left <= box_[0] + 2.0
                && top <= box_[1] + 2.0
                && right >= box_[2] - 2.0
                && bottom >= box_[3] - 2.0
        });
        if let Some(cover) = hidden_by {
            report(
                &[shown[*index], cover],
                "hidden_behind",
                "The first element is hidden behind the second.".to_owned(),
            );
            continue;
        }
        let marks: Vec<&&Element> = shown[index + 1..]
            .iter()
            .filter(|above| {
                let [left, top, right, bottom] = above.bounds();
                matches!(above.kind, Kind::Svg | Kind::Image | Kind::Qr)
                    && above.opacity.unwrap_or(1.0) > 0.5
                    && above.blend.is_none()
                    && left < box_[2]
                    && right > box_[0]
                    && top < box_[3]
                    && bottom > box_[1]
            })
            .collect();
        if marks.is_empty() {
            continue;
        }
        let lines = line_inks(shown[*index], fonts);
        let touched_by = marks.into_iter().find(|above| {
            let [left, top, right, bottom] = above.bounds();
            lines.iter().any(|line| {
                let w = line[2].min(right) - line[0].max(left);
                let h = line[3].min(bottom) - line[1].max(top);
                w > 3.0 && h > (line[3] - line[1]) * 0.2
            })
        });
        if let Some(above) = touched_by {
            report(
                &[shown[*index], above],
                "text_covered",
                "The second element lies over letters of the first. Move one of them; text in a shape is centered, \
                 so next to an icon use a text element of its own."
                    .to_owned(),
            );
        }
    }
}

fn is_opaque(fill: Option<&Fill>) -> bool {
    match fill {
        Some(Fill::Color(color)) => rgba(color).is_some_and(|[.., alpha]| alpha > 0.9),
        Some(Fill::Gradient(gradient)) => gradient
            .stops
            .iter()
            .all(|stop| rgba(&stop.color).is_some_and(|[.., alpha]| alpha > 0.9)),
        Some(Fill::Image(_)) => true,
        None => false,
    }
}

/// The colors behind a text, or none when a photo makes them unknown.
fn colors_behind(element: &Element, below: &[&Element], page: &Page) -> Option<Vec<String>> {
    let colors_of = |fill: &Fill| match fill {
        Fill::Color(color) => Some(vec![color.clone()]),
        Fill::Gradient(gradient) => Some(gradient.stops.iter().map(|stop| stop.color.clone()).collect()),
        Fill::Image(_) => None,
    };
    if element.kind == Kind::Shape && is_opaque(element.fill.as_ref()) {
        return element.fill.as_ref().and_then(colors_of);
    }
    let (cx, cy) = element.center();
    for under in below.iter().rev() {
        let [left, top, right, bottom] = under.bounds();
        if !(left..=right).contains(&cx) || !(top..=bottom).contains(&cy) {
            continue;
        }
        match under.kind {
            Kind::Image => return None,
            Kind::Shape if under.opacity.unwrap_or(1.0) > 0.9 && is_opaque(under.fill.as_ref()) => {
                return under.fill.as_ref().and_then(colors_of);
            }
            Kind::Shape if under.fill.is_some() => return None,
            _ => {}
        }
    }
    match &page.background {
        Some(fill) => colors_of(fill),
        None => Some(vec!["#ffffff".to_owned()]),
    }
}

fn check_contrast(
    element: &Element,
    below: &[&Element],
    page: &Page,
    size: f64,
    report: &mut dyn FnMut(&[&Element], &'static str, String),
) {
    // An effect or a gradient changes what the letters stand on or look like.
    if element.effect.is_some() || element.stroke.is_some() && element.kind == Kind::Text {
        return;
    }
    let Some(behind) = colors_behind(element, below, page) else {
        return;
    };
    let base = Base::of(element);
    let mut colors: Vec<String> = match &element.fill {
        Some(Fill::Gradient(gradient)) if element.kind == Kind::Text => {
            gradient.stops.iter().map(|stop| stop.color.clone()).collect()
        }
        Some(Fill::Color(color)) if element.kind == Kind::Text => vec![color.clone()],
        _ => element
            .runs
            .iter()
            .flatten()
            .filter(|run| !run.text.trim().is_empty())
            .map(|run| run.color.clone().unwrap_or_else(|| base.color.clone()))
            .collect(),
    };
    colors.sort();
    colors.dedup();
    let wanted = if size >= 24.0 || size >= 18.5 && base.weight >= 700 {
        3.0
    } else {
        4.5
    };
    for color in colors {
        // Where on a gradient the text stands is not known, so its colors count together.
        let found = behind.iter().map(|under| contrast(&color, under)).sum::<f64>() / behind.len() as f64;
        if found < wanted {
            report(
                &[element],
                "contrast",
                format!(
                    "The text color {color} is hard to read on {} (contrast {found:.1}, wanted {wanted}).",
                    behind.join(" and ")
                ),
            );
            return;
        }
    }
}

fn check_table(element: &Element, fonts: &Fonts, report: &mut dyn FnMut(&[&Element], &'static str, String)) {
    let rows = element.rows.as_deref().unwrap_or_default();
    let columns = rows.iter().map(Vec::len).max().unwrap_or_default();
    if rows.iter().any(|row| row.len() != columns) {
        report(
            &[element],
            "uneven_rows",
            "Not every row of the table has the same number of cells.".to_owned(),
        );
    }
    let base = Base::of(element);
    let (widths, _) = crate::render::table_grid(element, fonts);
    let padding = element.padding.unwrap_or(base.size * 0.55);
    let is_cut = rows.iter().any(|row| {
        row.iter().zip(&widths).any(|(cell, width)| {
            let run = crate::model::Run {
                text: cell.text.clone(),
                ..Default::default()
            };
            layout(&[run], &base, Some((width - padding * 2.0).max(1.0)), fonts).cuts_words
        })
    });
    if is_cut {
        report(
            &[element],
            "table_word_cut",
            "A word in the table is too wide for its column and is cut in two.".to_owned(),
        );
    }
}
