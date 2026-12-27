//! Draws elements and pages as SVG. The browser shows it, and the server turns it into files.

use std::fmt::Write;

use crate::chart;
use crate::fonts::Fonts;
use crate::model::{
    Blend, Cap, Crop, Dash, Document, EffectKind, Element, Fill, Filter, Fit, GradientKind, Kind, Page, Route, Run,
    Stroke, VAlign,
};
use crate::shapes;
use crate::svg::{escape, num, rgba, shade, view_box};
use crate::text::{Base, Layout, Painted, layout};

const EMPTY_FRAME: &str = "#e5e7eb";

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Keeps names inside the drawing apart when several drawings share one web page.
    pub prefix: String,
    /// What to put before a file id, such as `/docs/7/assets/`.
    pub assets: String,
    /// Leaves empty picture frames out, as in finished files.
    pub finished: bool,
    /// Draws the page without its background.
    pub transparent: bool,
}

struct Pen<'a> {
    fonts: &'a Fonts,
    options: &'a Options,
    /// Starts every name this element defines.
    name: String,
    defs: String,
    out: String,
}

/// An element at its place on the page.
pub fn element(element: &Element, fonts: &Fonts, options: &Options) -> String {
    if element.hidden {
        return String::new();
    }
    let mut pen = Pen {
        fonts,
        options,
        name: format!("{}{}", options.prefix, element.id),
        defs: String::new(),
        out: String::new(),
    };
    pen.content(element);
    let mut content = std::mem::take(&mut pen.out);
    if let Some(shadow) = &element.shadow {
        // Only the shadow is blurred, so the element itself stays sharp in a PDF.
        let reach = shadow.blur * 2.0 + shadow.x.abs().max(shadow.y.abs()) + 10.0;
        let id = format!("{}-shadow", pen.name);
        let [_, _, _, alpha] = rgba(&shadow.color).unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let _ = write!(
            pen.defs,
            r#"<filter id="{id}" filterUnits="userSpaceOnUse" x="{}" y="{}" width="{}" height="{}" color-interpolation-filters="sRGB"><feGaussianBlur in="SourceAlpha" stdDeviation="{}"/><feOffset dx="{}" dy="{}" result="s"/><feFlood flood-color="{}" flood-opacity="{}"/><feComposite in2="s" operator="in"/></filter>"#,
            num(-reach),
            num(-reach),
            num(element.w + reach * 2.0),
            num(element.h + reach * 2.0),
            num(shadow.blur / 2.0),
            num(shadow.x),
            num(shadow.y),
            &shadow.color[..shadow.color.len().min(7)],
            num(alpha),
        );
        content = format!(r#"<g filter="url(#{id})">{content}</g>{content}"#);
    }

    let mut transform = format!("translate({} {})", num(element.x), num(element.y));
    if element.rotation != 0.0 {
        let _ = write!(
            transform,
            " rotate({} {} {})",
            num(element.rotation),
            num(element.w / 2.0),
            num(element.h / 2.0)
        );
    }
    if element.flip_x || element.flip_y {
        let _ = write!(
            transform,
            " translate({} {}) scale({} {})",
            num(if element.flip_x { element.w } else { 0.0 }),
            num(if element.flip_y { element.h } else { 0.0 }),
            if element.flip_x { -1 } else { 1 },
            if element.flip_y { -1 } else { 1 }
        );
    }
    let mut out = format!(r#"<g transform="{transform}""#);
    if let Some(opacity) = element.opacity.filter(|opacity| *opacity < 1.0) {
        let _ = write!(out, r#" opacity="{}""#, num(opacity));
    }
    if let Some(blend) = element.blend.filter(|blend| *blend != Blend::Normal) {
        let name = serde_json::to_value(blend).unwrap_or_default();
        let _ = write!(out, r#" style="mix-blend-mode:{}""#, name.as_str().unwrap_or("normal"));
    }
    out.push('>');
    if !pen.defs.is_empty() {
        let _ = write!(out, "<defs>{}</defs>", pen.defs);
    }
    out + &content + "</g>"
}

/// The background of a page, running `bleed` past its edges.
pub fn background(page: &Page, size: (f64, f64), bleed: f64, options: &Options) -> String {
    let fonts = Fonts::default();
    let mut pen = Pen {
        fonts: &fonts,
        options,
        name: format!("{}{}-page", options.prefix, page.id),
        defs: String::new(),
        out: String::new(),
    };
    let (w, h) = (size.0 + bleed * 2.0, size.1 + bleed * 2.0);
    let white = Fill::Color("#ffffff".to_owned());
    let fill = page.background.as_ref().unwrap_or(&white);
    if !matches!(fill, Fill::Color(_)) {
        // A see-through picture lies on white paper, not on nothing.
        let _ = write!(pen.out, r##"<path fill="#ffffff" d="M0 0H{}V{}H0Z"/>"##, num(w), num(h));
    }
    pen.fill_outline(fill, &shapes::outline("rect", w, h, 0.0), w, h);
    format!(
        r#"<g transform="translate({b} {b})"><defs>{}</defs>{}</g>"#,
        pen.defs,
        pen.out,
        b = num(-bleed)
    )
}

/// A whole page as an SVG document. `around` adds room outside the page, for bleed and crop marks.
pub fn page(document: &Document, page: &Page, fonts: &Fonts, options: &Options, around: f64) -> String {
    let (w, h) = document.size_of(page);
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="{} {} {} {}">"#,
        num(w + around * 2.0),
        num(h + around * 2.0),
        num(-around),
        num(-around),
        num(w + around * 2.0),
        num(h + around * 2.0)
    );
    let bleed = document.bleed.min(around);
    let clip = format!("{}{}-edge", options.prefix, page.id);
    let _ = write!(
        out,
        r##"<defs><clipPath id="{clip}"><path d="M{x} {x}h{}v{}H{x}Z"/></clipPath></defs><g clip-path="url(#{clip})">"##,
        num(w + bleed * 2.0),
        num(h + bleed * 2.0),
        x = num(-bleed)
    );
    if !options.transparent {
        out += &background(page, (w, h), bleed, options);
    }
    for item in &page.elements {
        out += &element(item, fonts, options);
    }
    out += "</g>";
    if around > bleed {
        out += &crop_marks(w, h, bleed, around);
    }
    out + "</svg>"
}

fn crop_marks(w: f64, h: f64, bleed: f64, around: f64) -> String {
    let near = bleed + 3.0;
    let mut d = String::new();
    for y in [0.0, h] {
        let _ = write!(
            d,
            "M{} {y}H{}M{} {y}H{}",
            num(-around),
            num(-near),
            num(w + near),
            num(w + around),
            y = num(y)
        );
    }
    for x in [0.0, w] {
        let _ = write!(
            d,
            "M{x} {}V{}M{x} {}V{}",
            num(-around),
            num(-near),
            num(h + near),
            num(h + around),
            x = num(x)
        );
    }
    format!(r##"<path d="{d}" stroke="#000000" stroke-width="0.35" fill="none"/>"##)
}

/// Lays out the text of a `text` or `shape`, with where it starts inside the element.
pub fn text_of(element: &Element, fonts: &Fonts) -> Option<(Layout, f64, f64)> {
    let runs = element.runs.as_deref()?;
    let base = Base::of(element);
    if element.kind != Kind::Shape {
        let width = (element.w > 0.0 && !is_curved(element)).then_some(element.w);
        return Some((layout(runs, &base, width, fonts), 0.0, 0.0));
    }
    let [left, top, right, bottom] = shapes::text_margins(element.shape.as_deref().unwrap_or("rect"));
    let padding = element.padding.unwrap_or(base.size * 0.4);
    let x = element.w * left + padding;
    let y = element.h * top + padding;
    let room = element.h * (1.0 - top - bottom) - padding * 2.0;
    let laid = layout(
        runs,
        &base,
        Some((element.w * (1.0 - left - right) - padding * 2.0).max(1.0)),
        fonts,
    );
    let y = y + match element.valign.unwrap_or_default() {
        VAlign::Top => 0.0,
        VAlign::Middle => (room - laid.height) / 2.0,
        VAlign::Bottom => room - laid.height,
    };
    Some((laid, x, y))
}

pub fn is_curved(element: &Element) -> bool {
    element.kind == Kind::Text && element.curve.is_some_and(|curve| curve.abs() >= 1.0)
}

/// Room around the text of a table cell, as a multiple of the font size.
pub const CELL_PADDING: f64 = 0.55;

/// The width of every column and the height of every row of a table, at the size it has now.
pub fn table_grid(element: &Element, fonts: &Fonts) -> (Vec<f64>, Vec<f64>) {
    let rows = element.rows.as_deref().unwrap_or_default();
    let count = rows.iter().map(Vec::len).max().unwrap_or_default();
    let weights: Vec<f64> = (0..count)
        .map(|index| {
            element
                .columns
                .as_ref()
                .and_then(|columns| columns.get(index))
                .copied()
                .unwrap_or(1.0)
                .max(0.05)
        })
        .collect();
    let total: f64 = weights.iter().sum();
    let columns: Vec<f64> = weights.iter().map(|weight| weight / total * element.w).collect();
    let base = Base::of(element);
    let padding = element.padding.unwrap_or(base.size * CELL_PADDING);
    let mut heights: Vec<f64> = rows
        .iter()
        .enumerate()
        .map(|(row, cells)| {
            let tallest = cells
                .iter()
                .enumerate()
                .map(|(column, _)| cell_layout(element, row, column, columns[column] - padding * 2.0, fonts).height)
                .fold(base.size * base.line_height, f64::max);
            tallest + padding * 1.4
        })
        .collect();
    let needed: f64 = heights.iter().sum();
    if element.h > needed && needed > 0.0 {
        for height in &mut heights {
            *height *= element.h / needed;
        }
    }
    (columns, heights)
}

fn cell_layout(element: &Element, row: usize, column: usize, width: f64, fonts: &Fonts) -> Layout {
    let mut base = Base::of(element);
    let cell = &element.rows.as_deref().unwrap_or_default()[row][column];
    if element.header == Some(true) && row == 0 {
        base.weight = base.weight.max(700);
        base.color = element.header_color.clone().unwrap_or_else(|| "#ffffff".to_owned());
    }
    if let Some(weight) = cell.weight {
        base.weight = weight;
    }
    if let Some(color) = &cell.color {
        base.color.clone_from(color);
    }
    base.align = cell.align.unwrap_or(base.align);
    let run = Run {
        text: cell.text.clone(),
        ..Run::default()
    };
    layout(&[run], &base, Some(width.max(1.0)), fonts)
}

impl Pen<'_> {
    fn content(&mut self, element: &Element) {
        match element.kind {
            Kind::Text => self.text(element),
            Kind::Shape => self.shape(element),
            Kind::Line => self.connector(element),
            Kind::Path => self.path(element),
            Kind::Image => self.image(element),
            Kind::Svg => self.svg(element),
            Kind::Table => self.table(element),
            Kind::Chart => self.out += &chart::draw(element, self.fonts),
            Kind::Qr => self.qr(element),
        }
    }

    fn href(&self, source: &str) -> String {
        match source.strip_prefix("asset:") {
            Some(id) => escape(&format!("{}{id}", self.options.assets)),
            None => String::new(),
        }
    }

    /// The value of a `fill` attribute. Gradients are defined on the way.
    fn paint(&mut self, fill: &Fill, w: f64, h: f64) -> String {
        let gradient = match fill {
            Fill::Color(color) => return color.clone(),
            Fill::Image(_) => return EMPTY_FRAME.to_owned(),
            Fill::Gradient(gradient) => gradient,
        };
        let id = format!("{}-fill", self.name);
        let stops: String = gradient
            .stops
            .iter()
            .map(|stop| {
                let [r, g, b, alpha] = rgba(&stop.color).unwrap_or([0.0, 0.0, 0.0, 1.0]);
                format!(
                    r#"<stop offset="{}" stop-color="{}" stop-opacity="{}"/>"#,
                    num(stop.at),
                    crate::svg::hex([r, g, b]),
                    num(alpha)
                )
            })
            .collect();
        let (cx, cy) = (w / 2.0, h / 2.0);
        match gradient.gradient {
            GradientKind::Linear => {
                // Long enough for the first and last colors to reach the corners, like in CSS.
                let (sin, cos) = gradient.angle.to_radians().sin_cos();
                let half = (w * cos).abs() / 2.0 + (h * sin).abs() / 2.0;
                let _ = write!(
                    self.defs,
                    r#"<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}">{stops}</linearGradient>"#,
                    num(cx - cos * half),
                    num(cy - sin * half),
                    num(cx + cos * half),
                    num(cy + sin * half)
                );
            }
            GradientKind::Radial => {
                let _ = write!(
                    self.defs,
                    r#"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="{}" cy="{}" r="{}">{stops}</radialGradient>"#,
                    num(cx),
                    num(cy),
                    num(cx.hypot(cy))
                );
            }
        }
        format!("url(#{id})")
    }

    fn clip(&mut self, outline: &str) -> String {
        let id = format!("{}-clip", self.name);
        let _ = write!(
            self.defs,
            r#"<clipPath id="{id}"><path clip-rule="evenodd" d="{outline}"/></clipPath>"#
        );
        id
    }

    fn fill_outline(&mut self, fill: &Fill, outline: &str, w: f64, h: f64) {
        if let Fill::Image(image) = fill {
            let href = self.href(&image.image);
            let clip = self.clip(outline);
            let _ = write!(
                self.out,
                r#"<g clip-path="url(#{clip})" opacity="{}"><image href="{href}" width="{}" height="{}" preserveAspectRatio="xMidYMid slice"/></g>"#,
                num(image.opacity.unwrap_or(1.0)),
                num(w),
                num(h)
            );
            return;
        }
        let paint = self.paint(fill, w, h);
        let _ = write!(self.out, r#"<path fill-rule="evenodd" fill="{paint}" d="{outline}"/>"#);
    }

    fn text(&mut self, element: &Element) {
        let Some((laid, x, y)) = text_of(element, self.fonts) else {
            return;
        };
        let painted = if is_curved(element) {
            laid.paint_curved(self.fonts, element.w, element.curve.unwrap_or_default())
        } else {
            laid.paint(self.fonts, x, y)
        };
        let size = Base::of(element).size;
        let outline: String = painted.iter().map(|part| part.d.as_str()).collect();
        let main = painted.first().map_or("#111827", |part| part.color.as_str()).to_owned();
        let mut filled = true;

        if let Some(effect) = &element.effect {
            let amount = effect.amount.unwrap_or(50.0).clamp(0.0, 100.0) / 100.0;
            let color = effect.color.clone();
            let angle = effect.direction.unwrap_or(45.0).to_radians();
            let reach = size * (0.02 + amount * 0.12);
            let (dx, dy) = (angle.cos() * reach, angle.sin() * reach);
            let line = size * (0.01 + amount * 0.08);
            let copy = |x: f64, y: f64, paint: &str| {
                format!(
                    r#"<path transform="translate({} {})" {paint} d="{outline}"/>"#,
                    num(x),
                    num(y)
                )
            };
            match effect.kind {
                EffectKind::Shadow => {
                    let paint = format!(r#"fill="{}""#, color.unwrap_or_else(|| "#00000066".to_owned()));
                    self.out += &copy(dx, dy, &paint);
                }
                EffectKind::Lift => {
                    let blur = self.blur(size * (0.05 + amount * 0.15), element, size);
                    let paint = format!(
                        r#"filter="url(#{blur})" fill="{}" fill-opacity="{}""#,
                        color.unwrap_or_else(|| "#000000".to_owned()),
                        num(0.3 + amount * 0.5)
                    );
                    self.out += &copy(0.0, size * 0.06, &paint);
                }
                EffectKind::Hollow => filled = false,
                EffectKind::Splice => {
                    let paint = format!(r#"fill="{}""#, color.unwrap_or_else(|| shade(&main, 0.6)));
                    self.out += &copy(dx, dy, &paint);
                    filled = false;
                }
                EffectKind::Outline => {
                    let color = color.unwrap_or_else(|| "#ffffff".to_owned());
                    let paint = format!(
                        r#"fill="{color}" stroke="{color}" stroke-width="{}" stroke-linejoin="round""#,
                        num(line * 2.0)
                    );
                    self.out += &copy(0.0, 0.0, &paint);
                }
                EffectKind::Echo => {
                    let color = color.unwrap_or_else(|| main.clone());
                    for (step, opacity) in [(2.0, 0.2), (1.0, 0.45)] {
                        let paint = format!(r#"fill="{color}" fill-opacity="{opacity}""#);
                        self.out += &copy(dx * step, dy * step, &paint);
                    }
                }
                EffectKind::Glitch => {
                    self.out += &copy(-dx * 0.6, -dy * 0.3, r##"fill="#00f0ff""##);
                    self.out += &copy(dx * 0.6, dy * 0.3, r##"fill="#ff0050""##);
                }
                EffectKind::Neon => {
                    let color = color.unwrap_or_else(|| main.clone());
                    let blur = self.blur(size * (0.06 + amount * 0.14), element, size);
                    let paint = format!(
                        r#"filter="url(#{blur})" fill="{color}" stroke="{color}" stroke-width="{}""#,
                        num(size * 0.06)
                    );
                    self.out += &copy(0.0, 0.0, &paint);
                    self.out += &copy(0.0, 0.0, &paint);
                    let _ = write!(self.out, r#"<path fill="{}" d="{outline}"/>"#, shade(&color, 0.85));
                    return;
                }
                EffectKind::Background => {
                    let color = color.unwrap_or_else(|| "#fde047".to_owned());
                    let pad = size * (0.08 + amount * 0.3);
                    for line in laid.lines.iter().filter(|line| line.width > 0.0) {
                        let _ = write!(
                            self.out,
                            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{color}"/>"#,
                            num(x + line.x - pad),
                            num(y + line.top),
                            num(line.width + pad * 2.0),
                            num(line.height),
                            num(size * 0.15)
                        );
                    }
                }
            }
            if !filled {
                let _ = write!(
                    self.out,
                    r#"<path fill="none" stroke="{main}" stroke-width="{}" stroke-linejoin="round" d="{outline}"/>"#,
                    num(line)
                );
            }
        }
        if let Some(stroke) = &element.stroke {
            let _ = write!(
                self.out,
                r#"<path fill="none" stroke="{}" stroke-width="{}" stroke-linejoin="round" d="{outline}"/>"#,
                stroke.color,
                num(stroke.width * 2.0)
            );
        }
        if filled {
            self.write_text(&painted, element.fill.as_ref(), element.w, element.h);
        }
    }

    fn write_text(&mut self, painted: &[Painted], fill: Option<&Fill>, w: f64, h: f64) {
        let over = fill.map(|fill| self.paint(fill, w, h));
        for part in painted {
            let _ = write!(
                self.out,
                r#"<path fill="{}" d="{}"/>"#,
                over.as_deref().unwrap_or(&part.color),
                part.d
            );
        }
    }

    fn blur(&mut self, deviation: f64, element: &Element, reach: f64) -> String {
        let id = format!("{}-blur", self.name);
        let _ = write!(
            self.defs,
            r#"<filter id="{id}" filterUnits="userSpaceOnUse" x="{}" y="{}" width="{}" height="{}"><feGaussianBlur stdDeviation="{}"/></filter>"#,
            num(-reach),
            num(-reach),
            num(element.w + reach * 2.0),
            num(element.h + reach * 2.0),
            num(deviation)
        );
        id
    }

    fn shape(&mut self, element: &Element) {
        let outline = shapes::outline(
            element.shape.as_deref().unwrap_or("rect"),
            element.w,
            element.h,
            element.radius.unwrap_or_default(),
        );
        if let Some(fill) = &element.fill {
            self.fill_outline(fill, &outline, element.w, element.h);
        }
        self.stroke_outline(element.stroke.as_ref(), &outline);
        if let Some((laid, x, y)) = text_of(element, self.fonts) {
            let painted = laid.paint(self.fonts, x, y);
            self.write_text(&painted, None, element.w, element.h);
        }
    }

    fn stroke_outline(&mut self, stroke: Option<&Stroke>, outline: &str) {
        if let Some(stroke) = stroke.filter(|stroke| stroke.width > 0.0) {
            let _ = write!(
                self.out,
                r#"<path fill="none" stroke="{}" stroke-width="{}" stroke-linejoin="round"{} d="{outline}"/>"#,
                stroke.color,
                num(stroke.width),
                dashes(stroke)
            );
        }
    }

    fn connector(&mut self, element: &Element) {
        let (w, h) = (element.w, element.h);
        let fallback = Stroke {
            color: "#111827".to_owned(),
            width: 2.0,
            dash: None,
        };
        let stroke = element.stroke.as_ref().unwrap_or(&fallback);
        let route = element.route.unwrap_or_default();
        // A straight line runs through the middle of its box; the others join two corners.
        let (y1, y2) = match route {
            Route::Straight => (h / 2.0, h / 2.0),
            _ => (0.0, h),
        };
        let start = element.start.unwrap_or_default();
        let end = element.end.unwrap_or_default();
        let head = stroke.width * 2.0 + 5.0;
        // The line stops inside its head, so a pointed end stays pointed.
        let cut = |cap: Cap| match cap {
            Cap::Triangle | Cap::Diamond => head * 0.8,
            _ => 0.0,
        };
        let (from, to) = (cut(start), w - cut(end));
        let d = match route {
            Route::Straight => format!("M{} {y}L{} {y}", num(from), num(to), y = num(y1)),
            Route::Elbow => format!(
                "M{} {}L{m} {}L{m} {}L{} {}",
                num(from),
                num(y1),
                num(y1),
                num(y2),
                num(to),
                num(y2),
                m = num(w / 2.0)
            ),
            Route::Curve => format!(
                "M{} {}C{m} {} {m} {} {} {}",
                num(from),
                num(y1),
                num(y1),
                num(y2),
                num(to),
                num(y2),
                m = num(w / 2.0)
            ),
        };
        let _ = write!(
            self.out,
            r#"<path fill="none" stroke="{}" stroke-width="{}"{}{} d="{d}"/>"#,
            stroke.color,
            num(stroke.width),
            if route == Route::Straight {
                ""
            } else {
                r#" stroke-linejoin="round""#
            },
            dashes(stroke)
        );
        self.cap(start, 0.0, y1, -1.0, head, stroke);
        self.cap(end, w, y2, 1.0, head, stroke);
    }

    /// One end of a line; `towards` is 1 when it points right and -1 when it points left.
    fn cap(&mut self, cap: Cap, x: f64, y: f64, towards: f64, head: f64, stroke: &Stroke) {
        let half = head * 0.55;
        let back = |distance: f64| num(x - towards * distance);
        let (top, bottom) = (num(y - half), num(y + half));
        let y = num(y);
        let d = match cap {
            Cap::None => return,
            Cap::Arrow | Cap::Bar => {
                let d = if cap == Cap::Arrow {
                    format!("M{b} {top}L{} {y}L{b} {bottom}", num(x), b = back(head))
                } else {
                    format!("M{x} {top}L{x} {bottom}", x = num(x))
                };
                let _ = write!(
                    self.out,
                    r#"<path fill="none" stroke="{}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round" d="{d}"/>"#,
                    stroke.color,
                    num(stroke.width)
                );
                return;
            }
            Cap::Triangle => format!("M{b} {top}L{} {y}L{b} {bottom}Z", num(x), b = back(head)),
            Cap::Diamond => format!(
                "M{} {y}L{m} {top}L{} {y}L{m} {bottom}Z",
                num(x),
                back(head * 1.2),
                m = back(head * 0.6)
            ),
            Cap::Square => format!("M{} {top}H{}V{bottom}H{}Z", back(half), back(-half), back(half)),
            Cap::Circle => {
                let _ = write!(
                    self.out,
                    r#"<circle cx="{}" cy="{y}" r="{}" fill="{}"/>"#,
                    num(x),
                    num(half),
                    stroke.color
                );
                return;
            }
        };
        let _ = write!(self.out, r#"<path fill="{}" d="{d}"/>"#, stroke.color);
    }

    fn path(&mut self, element: &Element) {
        let (Some(d), Some([vw, vh])) = (&element.d, element.view) else {
            return;
        };
        let (sx, sy) = (element.w / vw.max(0.01), element.h / vh.max(0.01));
        let fill = match &element.fill {
            Some(fill) => self.paint(fill, vw, vh),
            None => "none".to_owned(),
        };
        let _ = write!(
            self.out,
            r#"<path transform="scale({:.5} {:.5})" fill="{fill}""#,
            sx, sy
        );
        if let Some(stroke) = &element.stroke {
            let _ = write!(
                self.out,
                r#" stroke="{}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round"{}"#,
                stroke.color,
                num(stroke.width / ((sx + sy) / 2.0).max(0.001)),
                dashes(stroke)
            );
        }
        let _ = write!(self.out, r#" d="{d}"/>"#);
    }

    fn image(&mut self, element: &Element) {
        let (w, h) = (element.w, element.h);
        let outline = shapes::outline(
            element.shape.as_deref().unwrap_or("rect"),
            w,
            h,
            element.radius.unwrap_or_default(),
        );
        let Some(source) = element.src.as_deref().filter(|source| !source.is_empty()) else {
            if !self.options.finished {
                self.empty_frame(&outline, w, h);
            }
            self.stroke_outline(element.stroke.as_ref(), &outline);
            return;
        };
        let href = self.href(source);
        let clip = self.clip(&outline);
        let crop = element.crop.clone().unwrap_or(Crop {
            x: 0.5,
            y: 0.5,
            zoom: 1.0,
        });
        let placed = match (element.fit.unwrap_or_default(), element.ratio) {
            (Fit::Cover, Some(ratio)) if ratio > 0.0 => {
                let zoom = crop.zoom.max(1.0);
                let (iw, ih) = if ratio > w / h {
                    (h * zoom * ratio, h * zoom)
                } else {
                    (w * zoom, w * zoom / ratio)
                };
                format!(
                    r#"x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none""#,
                    num((w - iw) * crop.x),
                    num((h - ih) * crop.y),
                    num(iw),
                    num(ih)
                )
            }
            (fit, _) => format!(
                r#"width="{}" height="{}" preserveAspectRatio="xMidYMid {}""#,
                num(w),
                num(h),
                if fit == Fit::Cover { "slice" } else { "meet" }
            ),
        };
        let filter = element.filter.as_ref().map(|filter| self.photo_filter(filter, w, h));
        let filter = filter
            .flatten()
            .map(|id| format!(r#" filter="url(#{id})""#))
            .unwrap_or_default();
        let _ = write!(
            self.out,
            r#"<g clip-path="url(#{clip})"><g{filter}><image href="{href}" {placed}/></g>"#
        );
        if let Some(strength) = element
            .filter
            .as_ref()
            .map(|filter| filter.vignette)
            .filter(|v| *v > 0.0)
        {
            let id = format!("{}-vignette", self.name);
            let _ = write!(
                self.defs,
                r##"<radialGradient id="{id}" cx="0.5" cy="0.5" r="0.75"><stop offset="0.5" stop-color="#000000" stop-opacity="0"/><stop offset="1" stop-color="#000000" stop-opacity="{}"/></radialGradient>"##,
                num(strength.min(100.0) / 100.0)
            );
            let _ = write!(
                self.out,
                r#"<path fill="url(#{id})" d="M0 0H{}V{}H0Z"/>"#,
                num(w),
                num(h)
            );
        }
        self.out += "</g>";
        self.stroke_outline(element.stroke.as_ref(), &outline);
    }

    fn empty_frame(&mut self, outline: &str, w: f64, h: f64) {
        let size = w.min(h) * 0.3;
        let _ = write!(
            self.out,
            r##"<path fill="{EMPTY_FRAME}" fill-rule="evenodd" d="{outline}"/><path transform="translate({} {}) scale({:.4})" fill="#9ca3af" d="M8 6a3 3 0 1 1 0 6a3 3 0 1 1 0-6ZM0 24L8 14L12 19L17 11L24 24Z"/>"##,
            num((w - size) / 2.0),
            num((h - size) / 2.0),
            size / 24.0
        );
    }

    fn photo_filter(&mut self, filter: &Filter, w: f64, h: f64) -> Option<String> {
        let matrix = color_matrix(filter);
        if matrix.is_none() && filter.blur <= 0.0 {
            return None;
        }
        let id = format!("{}-photo", self.name);
        let _ = write!(
            self.defs,
            r#"<filter id="{id}" filterUnits="userSpaceOnUse" x="0" y="0" width="{}" height="{}" color-interpolation-filters="sRGB">"#,
            num(w),
            num(h)
        );
        if let Some(matrix) = matrix {
            let values: Vec<String> = matrix.iter().map(|value| format!("{value:.4}")).collect();
            let _ = write!(
                self.defs,
                r#"<feColorMatrix type="matrix" values="{} 0 0 0 1 0"/>"#,
                values.join(" ")
            );
        }
        if filter.blur > 0.0 {
            let _ = write!(
                self.defs,
                r#"<feGaussianBlur stdDeviation="{}"/>"#,
                num(w.min(h) * filter.blur.min(100.0) / 100.0 * 0.06)
            );
        }
        self.defs += "</filter>";
        Some(id)
    }

    fn svg(&mut self, element: &Element) {
        let Some(source) = &element.svg else { return };
        let Some([x, y, w, h]) = view_box(source) else { return };
        let mut drawing = source.clone();
        for (from, to) in element.colors.iter().flatten() {
            drawing = replace_color(&drawing, from, to);
        }
        // Names inside the drawing must not meet those of another one.
        drawing = drawing
            .replace(r#" id=""#, &format!(r#" id="{}-"#, self.name))
            .replace("url(#", &format!("url(#{}-", self.name))
            .replace(r##"href="#"##, &format!(r##"href="#{}-"##, self.name));
        let inner = drawing.split_once('>').map_or("", |(_, rest)| rest);
        let root = drawing.split_once('>').map_or("", |(root, _)| root);
        let inner = inner.strip_suffix("</svg>").unwrap_or(inner);
        let kept: String = root_paint(root);
        let scale = (element.w / w).min(element.h / h);
        let color = element.color.as_deref().unwrap_or("#111827");
        let _ = write!(
            self.out,
            r#"<g transform="translate({} {}) scale({scale:.5}) translate({} {})" color="{color}"><g{kept}>{inner}</g></g>"#,
            num((element.w - w * scale) / 2.0),
            num((element.h - h * scale) / 2.0),
            num(-x),
            num(-y)
        );
    }

    fn table(&mut self, element: &Element) {
        let (columns, heights) = table_grid(element, self.fonts);
        let rows = element.rows.as_deref().unwrap_or_default();
        let base = Base::of(element);
        let padding = element.padding.unwrap_or(base.size * CELL_PADDING);
        let (w, h) = (columns.iter().sum::<f64>(), heights.iter().sum::<f64>());
        let outline = shapes::outline("rect", w, h, element.radius.unwrap_or_default());
        let clip = self.clip(&outline);
        let _ = write!(self.out, r#"<g clip-path="url(#{clip})">"#);
        if let Some(fill) = &element.fill {
            let paint = self.paint(fill, w, h);
            let _ = write!(self.out, r#"<path fill="{paint}" d="M0 0H{}V{}H0Z"/>"#, num(w), num(h));
        }
        let has_header = element.header == Some(true);
        let mut top = 0.0;
        for (row, cells) in rows.iter().enumerate() {
            let is_header = has_header && row == 0;
            let row_fill = if is_header {
                Some(element.header_fill.as_deref().unwrap_or("#1f2937"))
            } else if (row + usize::from(!has_header)) % 2 == 0 {
                element.stripe.as_deref()
            } else {
                None
            };
            if let Some(color) = row_fill {
                self.block(0.0, top, w, heights[row], color);
            }
            let mut left = 0.0;
            for (column, cell) in cells.iter().enumerate() {
                if let Some(color) = &cell.fill {
                    self.block(left, top, columns[column], heights[row], color);
                }
                let laid = cell_layout(element, row, column, columns[column] - padding * 2.0, self.fonts);
                let y = top + (heights[row] - laid.height) / 2.0;
                for part in laid.paint(self.fonts, left + padding, y) {
                    let _ = write!(self.out, r#"<path fill="{}" d="{}"/>"#, part.color, part.d);
                }
                left += columns[column];
            }
            top += heights[row];
        }
        self.out += "</g>";
        if let Some(stroke) = element.stroke.as_ref().filter(|stroke| stroke.width > 0.0) {
            let mut grid = String::new();
            let mut at = 0.0;
            for height in heights.iter().take(heights.len().saturating_sub(1)) {
                at += height;
                let _ = write!(grid, "M0 {}H{}", num(at), num(w));
            }
            at = 0.0;
            for width in columns.iter().take(columns.len().saturating_sub(1)) {
                at += width;
                let _ = write!(grid, "M{} 0V{}", num(at), num(h));
            }
            self.stroke_outline(Some(stroke), &(grid + &outline));
        }
    }

    fn block(&mut self, x: f64, y: f64, w: f64, h: f64, color: &str) {
        let _ = write!(
            self.out,
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{color}"/>"#,
            num(x),
            num(y),
            num(w),
            num(h)
        );
    }

    fn qr(&mut self, element: &Element) {
        let value = element.value.as_deref().unwrap_or_default();
        let Ok(code) = qrcodegen::QrCode::encode_text(value, qrcodegen::QrCodeEcc::Medium) else {
            return;
        };
        let quiet = 2;
        let count = code.size() + quiet * 2;
        let side = element.w.min(element.h);
        let mut d = String::new();
        for y in 0..code.size() {
            let mut x = 0;
            while x < code.size() {
                let from = x;
                while x < code.size() && code.get_module(x, y) {
                    x += 1;
                }
                if x > from {
                    let _ = write!(d, "M{} {}h{}v1h-{}z", from + quiet, y + quiet, x - from, x - from);
                }
                x += 1;
            }
        }
        let background = element.fill.as_ref().and_then(Fill::color).unwrap_or("#ffffff");
        let _ = write!(
            self.out,
            r#"<g transform="translate({} {}) scale({:.5})"><path fill="{background}" d="M0 0H{count}V{count}H0Z"/><path shape-rendering="crispEdges" fill="{}" d="{d}"/></g>"#,
            num((element.w - side) / 2.0),
            num((element.h - side) / 2.0),
            side / f64::from(count),
            element.color.as_deref().unwrap_or("#111827")
        );
    }
}

fn dashes(stroke: &Stroke) -> String {
    let width = stroke.width.max(0.5);
    match stroke.dash {
        Some(Dash::Dashed) => format!(r#" stroke-dasharray="{} {}""#, num(width * 4.0), num(width * 3.0)),
        Some(Dash::Dotted) => format!(
            r#" stroke-linecap="round" stroke-dasharray="0.01 {}""#,
            num(width * 2.5)
        ),
        _ => String::new(),
    }
}

/// Paint set on the root of a drawing applies to all of it, as icons rely on.
fn root_paint(root: &str) -> String {
    let mut kept = String::new();
    let mut rest = root;
    while let Some(at) = rest.find("=\"") {
        let name = rest[..at].rsplit(' ').next().unwrap_or_default();
        let value = &rest[at + 2..];
        let Some(end) = value.find('"') else { break };
        if name != "viewBox" && name != "id" && name != "preserveAspectRatio" {
            let _ = write!(kept, r#" {name}="{}""#, &value[..end]);
        }
        rest = &value[end + 1..];
    }
    kept
}

fn replace_color(drawing: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(drawing.len());
    let mut rest = drawing;
    let lower = drawing.to_ascii_lowercase();
    let from = format!("=\"{}\"", from.to_ascii_lowercase());
    let mut offset = 0;
    while let Some(at) = lower[offset..].find(&from) {
        out.push_str(&rest[..at]);
        let _ = write!(out, "=\"{to}\"");
        rest = &rest[at + from.len()..];
        offset += at + from.len();
    }
    out + rest
}

/// All color adjustments as the first three rows of one SVG color matrix, or nothing when none is set.
fn color_matrix(filter: &Filter) -> Option<Vec<f64>> {
    type Matrix = [[f64; 4]; 3];
    const SAME: Matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
    const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];
    fn then(first: Matrix, second: Matrix) -> Matrix {
        let mut out = [[0.0; 4]; 3];
        for (row, target) in out.iter_mut().enumerate() {
            for (column, value) in target.iter_mut().enumerate() {
                *value = (0..3).map(|at| second[row][at] * first[at][column]).sum();
            }
            target[3] += second[row][3];
        }
        out
    }
    fn scale(by: [f64; 3], add: f64) -> Matrix {
        let mut out = SAME;
        for (row, target) in out.iter_mut().enumerate() {
            target[row] = by[row];
            target[3] = add;
        }
        out
    }
    fn mix(target: Matrix, share: f64) -> Matrix {
        let mut out = SAME;
        for (row, values) in out.iter_mut().enumerate() {
            for (column, value) in values.iter_mut().enumerate() {
                *value += (target[row][column] - *value) * share;
            }
        }
        out
    }

    let share = |value: f64| value.clamp(-100.0, 100.0) / 100.0;
    let mut matrix = SAME;
    if filter.brightness != 0.0 {
        matrix = then(matrix, scale([1.0 + share(filter.brightness) * 0.6; 3], 0.0));
    }
    if filter.contrast != 0.0 {
        let by = 1.0 + share(filter.contrast) * if filter.contrast > 0.0 { 1.0 } else { 0.7 };
        matrix = then(matrix, scale([by; 3], 0.5 - 0.5 * by));
    }
    if filter.saturation != 0.0 {
        let gray = [LUMA; 3].map(|[r, g, b]| [r, g, b, 0.0]);
        matrix = then(matrix, mix(gray, -share(filter.saturation)));
    }
    if filter.warmth != 0.0 {
        let by = share(filter.warmth) * 0.25;
        matrix = then(matrix, scale([1.0 + by, 1.0, 1.0 - by], 0.0));
    }
    if filter.tint != 0.0 {
        let by = share(filter.tint) * 0.2;
        matrix = then(matrix, scale([1.0 + by / 2.0, 1.0 - by, 1.0 + by / 2.0], 0.0));
    }
    if filter.sepia > 0.0 {
        let sepia = [
            [0.393, 0.769, 0.189, 0.0],
            [0.349, 0.686, 0.168, 0.0],
            [0.272, 0.534, 0.131, 0.0],
        ];
        matrix = then(matrix, mix(sepia, share(filter.sepia)));
    }
    if filter.fade > 0.0 {
        let by = share(filter.fade) * 0.35;
        matrix = then(matrix, scale([1.0 - by; 3], by));
    }
    if let Some([dark, light]) = &filter.duotone {
        let dark = rgba(dark).unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let light = rgba(light).unwrap_or([1.0; 4]);
        let mut duotone = SAME;
        for (row, target) in duotone.iter_mut().enumerate() {
            let span = light[row] - dark[row];
            *target = [LUMA[0] * span, LUMA[1] * span, LUMA[2] * span, dark[row]];
        }
        matrix = then(matrix, duotone);
    }
    (matrix != SAME).then(|| {
        matrix
            .iter()
            .flat_map(|[r, g, b, add]| [*r, *g, *b, 0.0, *add])
            .collect()
    })
}
