//! Turns pages into PNG, JPEG and PDF files.

use std::collections::HashMap;
use std::sync::Arc;

use krilla::color::rgb;
use krilla::geom::{Point, Rect, Size, Transform};
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::text::{Font, TextDirection};
use krilla_svg::{SurfaceExt, SvgSettings};
use resvg::{tiny_skia, usvg};

use crate::fonts::Fonts;
use crate::model::{Document, Element, Fit, Kind, Page, Unit};
use crate::render::{self, Options, is_curved, text_of};

/// Pixels of a design against points of a PDF.
const POINTS: f64 = 72.0 / 96.0;
/// Room around the paper for crop marks.
const MARK_ROOM: f64 = 28.0;
/// Enough for A3 at 300 dots per inch.
const MAX_PIXELS: f64 = 40_000_000.0;

/// Larger than any camera makes; a tiny file may claim far more and fill the memory when it is opened.
const MAX_SOURCE_PIXELS: f64 = 60_000_000.0;

/// Whether a picture is small enough to be opened. Drawings have no pixels of their own.
pub fn can_open(bytes: &[u8]) -> bool {
    let is_picture = matches!(
        bytes,
        [0x89, b'P', ..] | [0xff, 0xd8, ..] | [b'G', b'I', b'F', ..] | [b'R', b'I', b'F', b'F', ..]
    );
    !is_picture || crate::image_size(bytes).is_some_and(|(w, h)| w * h <= MAX_SOURCE_PIXELS)
}

/// The bytes of the images a design shows, by file id.
pub type Assets = HashMap<String, Arc<Vec<u8>>>;

fn options(transparent: bool) -> Options {
    Options {
        prefix: "x".to_owned(),
        assets: "asset:".to_owned(),
        finished: true,
        transparent,
    }
}

fn parse(svg: &str, assets: &Assets) -> Result<usvg::Tree, String> {
    let settings = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            // Only files of the page are read, never the disk or the network.
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|href, _| {
                let bytes = Arc::clone(assets.get(href.strip_prefix("asset:")?)?);
                if !can_open(&bytes) {
                    return None;
                }
                match bytes.as_slice() {
                    [0x89, b'P', b'N', b'G', ..] => Some(usvg::ImageKind::PNG(bytes)),
                    [0xff, 0xd8, ..] => Some(usvg::ImageKind::JPEG(bytes)),
                    [b'G', b'I', b'F', ..] => Some(usvg::ImageKind::GIF(bytes)),
                    [b'R', b'I', b'F', b'F', ..] => Some(usvg::ImageKind::WEBP(bytes)),
                    _ => {
                        let cleaned = crate::svg::clean(std::str::from_utf8(&bytes).ok()?).ok()?;
                        let named = cleaned.replacen("<svg", r#"<svg xmlns="http://www.w3.org/2000/svg""#, 1);
                        usvg::Tree::from_str(&named, &usvg::Options::default())
                            .ok()
                            .map(usvg::ImageKind::SVG)
                    }
                }
            }),
        },
        ..usvg::Options::default()
    };
    usvg::Tree::from_str(svg, &settings).map_err(|error| format!("The page could not be drawn: {error}"))
}

/// How many pixels a page has as a picture at this scale.
pub fn pixels(document: &Document, page: &Page, scale: f64) -> f64 {
    let (w, h) = document.size_of(page);
    (w * h * scale * scale).min(MAX_PIXELS)
}

fn raster(
    document: &Document,
    page: &Page,
    fonts: &Fonts,
    assets: &Assets,
    scale: f64,
    transparent: bool,
) -> Result<tiny_skia::Pixmap, String> {
    let (w, h) = document.size_of(page);
    let scale = scale.min((MAX_PIXELS / (w * h)).sqrt());
    let tree = parse(&render::page(document, page, fonts, &options(transparent), 0.0), assets)?;
    let mut pixmap = tiny_skia::Pixmap::new(((w * scale).round() as u32).max(1), ((h * scale).round() as u32).max(1))
        .ok_or("The picture is too large.")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale as f32, scale as f32),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap)
}

pub fn png(
    document: &Document,
    page: &Page,
    fonts: &Fonts,
    assets: &Assets,
    scale: f64,
    transparent: bool,
) -> Result<Vec<u8>, String> {
    raster(document, page, fonts, assets, scale, transparent)?
        .encode_png()
        .map_err(|error| error.to_string())
}

pub fn jpeg(
    document: &Document,
    page: &Page,
    fonts: &Fonts,
    assets: &Assets,
    scale: f64,
    quality: u8,
) -> Result<Vec<u8>, String> {
    let pixmap = raster(document, page, fonts, assets, scale, false)?;
    let side = |side: u32| u16::try_from(side).map_err(|_| "The picture is too large for a JPEG.".to_owned());
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, quality)
        .encode(
            pixmap.data(),
            side(pixmap.width())?,
            side(pixmap.height())?,
            jpeg_encoder::ColorType::Rgba,
        )
        .map_err(|error| error.to_string())?;
    Ok(out)
}

/// A page as SVG with its pictures inside, so the file works on its own. `encode` writes base64.
pub fn svg(document: &Document, page: &Page, fonts: &Fonts, assets: &Assets, encode: fn(&[u8]) -> String) -> String {
    let mut out = render::page(document, page, fonts, &options(false), 0.0);
    for (id, bytes) in assets {
        let kind = match bytes.as_slice() {
            [0x89, b'P', ..] => "image/png",
            [0xff, 0xd8, ..] => "image/jpeg",
            [b'G', b'I', b'F', ..] => "image/gif",
            [b'R', b'I', b'F', b'F', ..] => "image/webp",
            _ => "image/svg+xml",
        };
        let link = format!(r#"href="asset:{id}""#);
        if out.contains(&link) {
            out = out.replace(&link, &format!(r#"href="data:{kind};base64,{}""#, encode(bytes)));
        }
    }
    out
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PdfOptions {
    /// Runs the background past the edge, by the bleed of the design or 3 mm.
    pub bleed: bool,
    pub crop_marks: bool,
}

pub fn pdf(
    document: &Document,
    pages: &[&Page],
    title: &str,
    fonts: &Fonts,
    assets: &Assets,
    wanted: PdfOptions,
) -> Result<Vec<u8>, String> {
    let mut document = document.clone();
    document.bleed = match (wanted.bleed, document.bleed) {
        (false, _) => 0.0,
        (true, 0.0) => 3.0 / 25.4 * 96.0,
        (true, bleed) => bleed,
    };
    let bleed = document.bleed;
    let around = bleed + if wanted.crop_marks { MARK_ROOM } else { 0.0 };
    let mut file = krilla::Document::new();
    file.set_metadata(Metadata::new().title(title.to_owned()));
    let mut loaded: HashMap<usize, Option<Font>> = HashMap::new();
    for page in pages {
        let (w, h) = document.size_of(page);
        let (w, h) = (paper_side(w, document.unit), paper_side(h, document.unit));
        let page = &Page {
            width: Some(w),
            height: Some(h),
            ..run_over_edges(page, (w, h), bleed)
        };
        let full = ((w + around * 2.0) * POINTS, (h + around * 2.0) * POINTS);
        let tree = parse(&render::page(&document, page, fonts, &options(false), around), assets)?;
        let size = Size::from_wh(full.0 as f32, full.1 as f32).ok_or("The page has no size.")?;
        let inset = |by: f64| {
            let by = by * POINTS;
            Rect::from_ltrb(by as f32, by as f32, (full.0 - by) as f32, (full.1 - by) as f32)
        };
        let settings = PageSettings::new(size)
            .with_trim_box(inset(around))
            .with_bleed_box(inset(around - document.bleed));
        let mut sheet = file.start_page_with(settings);
        let mut surface = sheet.surface();
        surface
            .draw_svg(
                &tree,
                size,
                SvgSettings {
                    embed_text: false,
                    filter_scale: 3.0,
                },
            )
            .ok_or("The page could not be written.")?;
        // Letters are drawn as shapes; an unseen copy of the text lets people search and copy it.
        surface.set_fill(Some(Fill {
            paint: rgb::Color::black().into(),
            opacity: NormalizedF32::ZERO,
            rule: krilla::paint::FillRule::NonZero,
        }));
        for element in page.elements.iter().filter(|element| !element.hidden) {
            speak(&mut surface, element, fonts, around, &mut loaded);
        }
        surface.finish();
        sheet.finish();
    }
    file.finish()
        .map_err(|error| format!("The PDF could not be written: {error:?}"))
}

/// The exact side of paper measured in millimeters: 794 pixels are meant as the 210 mm of A4.
fn paper_side(pixels: f64, unit: Unit) -> f64 {
    let exact = (pixels * 25.4 / 96.0).round() / 25.4 * 96.0;
    let is_metric = matches!(unit, Unit::Mm | Unit::Cm);
    if is_metric && (exact - pixels).abs() < 0.75 {
        exact
    } else {
        pixels
    }
}

/// Colors and photos that end at the edge of the paper go on into the bleed, so a cut that is a
/// little off leaves no white line.
fn run_over_edges(page: &Page, (w, h): (f64, f64), bleed: f64) -> Page {
    let mut page = page.clone();
    for element in &mut page.elements {
        let is_panel = match element.kind {
            Kind::Shape => matches!(element.shape.as_deref(), None | Some("rect")) && element.runs.is_none(),
            Kind::Image => element.shape.is_none() && element.fit != Some(Fit::Contain),
            _ => false,
        };
        if !is_panel || element.rotation != 0.0 || element.radius.is_some() || element.stroke.is_some() {
            continue;
        }
        let far = |from: f64, to: f64, side: f64| {
            (
                if from.abs() <= 1.0 { -bleed } else { from },
                if (to - side).abs() <= 1.0 { side + bleed } else { to },
            )
        };
        let (left, right) = far(element.x, element.x + element.w, w);
        let (top, bottom) = far(element.y, element.y + element.h, h);
        (element.x, element.w) = (left, right - left);
        (element.y, element.h) = (top, bottom - top);
    }
    page
}

fn speak(
    surface: &mut krilla::surface::Surface<'_>,
    element: &Element,
    fonts: &Fonts,
    around: f64,
    loaded: &mut HashMap<usize, Option<Font>>,
) {
    if !matches!(element.kind, Kind::Text | Kind::Shape) || is_curved(element) || !element.has_text() {
        return;
    }
    let Some((laid, x, y)) = text_of(element, fonts) else {
        return;
    };
    let points = POINTS as f32;
    surface.push_transform(&Transform::from_scale(points, points));
    surface.push_transform(&Transform::from_translate(
        (element.x + around) as f32,
        (element.y + around) as f32,
    ));
    surface.push_transform(&Transform::from_rotate_at(
        element.rotation as f32,
        (element.w / 2.0) as f32,
        (element.h / 2.0) as f32,
    ));
    for line in laid.spoken() {
        let font = loaded
            .entry(line.file)
            .or_insert_with(|| Font::new(fonts.data(line.file).to_vec().into(), 0));
        if let Some(font) = font {
            surface.draw_text(
                Point::from_xy((x + line.x) as f32, (y + line.baseline) as f32),
                font.clone(),
                line.size as f32,
                line.text,
                false,
                TextDirection::Auto,
            );
        }
    }
    surface.pop();
    surface.pop();
    surface.pop();
}
