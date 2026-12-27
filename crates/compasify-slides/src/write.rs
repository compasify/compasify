//! Writes a document of the design engine as a PowerPoint file. Texts, shapes, tables and charts
//! stay editable; what PowerPoint has no counterpart for becomes a picture of itself.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use compasify_design::export::{Assets, png};
use compasify_design::{
    Align, Blend, CELL_PADDING, Cap, Crop, DEFAULT_FONT, Dash, Document, Element, Fill, Fit, Fonts, GradientKind, Kind,
    List, Page, Route, Run, Stroke, TextBase, VAlign, image_size, is_curved, rgba, shape_outline, table_grid,
    text_margins, text_of,
};

use crate::xml::escape;
use crate::{EMU, chart, path};

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const SPACES: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const KINDS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const EMPTY_TREE: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;
const COLOR_MAP: &str = r#"bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink""#;
/// PowerPoint refuses slides under 1 inch and over 56 inches.
const SIDES: std::ops::RangeInclusive<f64> = 96.0..=5376.0;

fn emu(pixels: f64) -> i64 {
    (pixels * EMU).round() as i64
}

/// Hundredths of a point, as sizes of text are written.
fn points(pixels: f64) -> i64 {
    (pixels * 75.0).round() as i64
}

fn color(value: &str, opacity: f64) -> String {
    let [.., alpha] = rgba(value).unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let hex = match value.len() {
        4 => value[1..].chars().flat_map(|ch| [ch, ch]).collect::<String>(),
        7 | 9 => value[1..7].to_owned(),
        _ => "000000".to_owned(),
    }
    .to_uppercase();
    let alpha = alpha * opacity;
    if alpha < 0.999 {
        format!(
            r#"<a:srgbClr val="{hex}"><a:alpha val="{}"/></a:srgbClr>"#,
            (alpha * 100_000.0).round()
        )
    } else {
        format!(r#"<a:srgbClr val="{hex}"/>"#)
    }
}

pub fn solid(value: &str) -> String {
    format!("<a:solidFill>{}</a:solidFill>", color(value, 1.0))
}

/// Writes a document. Its pictures are found in `assets` by the number after `asset:`.
pub fn write(document: &Document, fonts: &Fonts, assets: &Assets) -> Result<Vec<u8>, String> {
    if !SIDES.contains(&document.width) || !SIDES.contains(&document.height) {
        return Err("PowerPoint slides are 96 to 5376 pixels wide and high. Change the size first.".to_owned());
    }
    let mut deck = Deck {
        document,
        fonts,
        assets,
        files: Vec::new(),
        types: String::new(),
        media: Vec::new(),
        charts: 0,
    };
    for (index, page) in document.pages.iter().enumerate() {
        deck.slide(index + 1, page)?;
    }
    deck.finish()
}

struct Deck<'a> {
    document: &'a Document,
    fonts: &'a Fonts,
    assets: &'a Assets,
    files: Vec<(String, Vec<u8>)>,
    types: String,
    /// Names of the asset pictures written so far.
    media: Vec<(String, String)>,
    charts: usize,
}

struct Slide {
    links: String,
    count: usize,
    next_id: usize,
}

impl Slide {
    fn link(&mut self, kind: &str, target: &str, is_outside: bool) -> String {
        self.count += 1;
        let id = format!("rId{}", self.count);
        let _ = write!(
            self.links,
            r#"<Relationship Id="{id}" Type="{KINDS}/{kind}" Target="{}"{}/>"#,
            escape(target),
            if is_outside { r#" TargetMode="External""# } else { "" }
        );
        id
    }

    /// The id, name and click of a shape.
    fn name(&mut self, element: &Element) -> String {
        self.next_id += 1;
        let kind = match element.kind {
            Kind::Text => "Text",
            Kind::Shape => "Shape",
            Kind::Line => "Line",
            Kind::Path => "Drawing",
            Kind::Image | Kind::Svg => "Picture",
            Kind::Table => "Table",
            Kind::Chart => "Chart",
            Kind::Qr => "QR code",
        };
        let name = element.name.as_deref().filter(|name| !name.is_empty());
        let click = element.link.as_ref().map_or_else(String::new, |link| {
            format!(r#"<a:hlinkClick r:id="{}"/>"#, self.link("hyperlink", link, true))
        });
        format!(
            r#"<p:cNvPr id="{}" name="{}"{}>{click}</p:cNvPr>"#,
            self.next_id,
            escape(name.unwrap_or(&format!("{kind} {}", self.next_id))),
            name.map_or_else(String::new, |name| format!(r#" descr="{}""#, escape(name)))
        )
    }
}

/// A box with its turn and mirroring. `tag` is `a:xfrm`, or `p:xfrm` in a frame.
fn place(tag: &str, element: &Element) -> String {
    let mut out = format!("<{tag}");
    if element.rotation != 0.0 {
        let _ = write!(out, r#" rot="{}""#, (element.rotation * 60_000.0).round() as i64);
    }
    if element.flip_x {
        out += r#" flipH="1""#;
    }
    if element.flip_y {
        out += r#" flipV="1""#;
    }
    let _ = write!(
        out,
        r#"><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></{tag}>"#,
        emu(element.x),
        emu(element.y),
        emu(element.w).max(0),
        emu(element.h).max(0)
    );
    out
}

fn geometry(name: &str, w: f64, h: f64, radius: f64) -> String {
    let preset = |name: &str| format!(r#"<a:prstGeom prst="{name}"><a:avLst/></a:prstGeom>"#);
    let round = |part: f64| {
        format!(
            r#"<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val {}"/></a:avLst></a:prstGeom>"#,
            (part.clamp(0.0, 0.5) * 100_000.0).round()
        )
    };
    match name {
        "rect" if radius > 0.0 => round(radius / w.min(h).max(0.01)),
        "rect" => preset("rect"),
        "pill" => round(0.5),
        "ellipse" => preset("ellipse"),
        "triangle" => preset("triangle"),
        "right_triangle" => preset("rtTriangle"),
        "diamond" => preset("diamond"),
        name => match path::parse(&shape_outline(name, w, h, radius)) {
            Some(steps) => path::to_geometry(&steps, w, h),
            None => preset("rect"),
        },
    }
}

fn line(stroke: Option<&Stroke>, opacity: f64, ends: Option<(Cap, Cap)>) -> String {
    let Some(stroke) = stroke.filter(|stroke| stroke.width > 0.0) else {
        return "<a:ln><a:noFill/></a:ln>".to_owned();
    };
    let dash = match stroke.dash {
        Some(Dash::Dashed) => r#"<a:prstDash val="dash"/>"#,
        Some(Dash::Dotted) => r#"<a:prstDash val="sysDot"/>"#,
        _ => "",
    };
    let end = |tag: &str, cap: Cap| {
        let kind = match cap {
            Cap::None | Cap::Bar => return String::new(),
            Cap::Arrow => "arrow",
            Cap::Triangle => "triangle",
            Cap::Circle => "oval",
            Cap::Square | Cap::Diamond => "diamond",
        };
        format!(r#"<a:{tag} type="{kind}"/>"#)
    };
    let ends = ends.map_or_else(String::new, |(start, stop)| {
        end("headEnd", start) + &end("tailEnd", stop)
    });
    format!(
        r#"<a:ln w="{}"><a:solidFill>{}</a:solidFill>{dash}<a:round/>{ends}</a:ln>"#,
        emu(stroke.width),
        color(&stroke.color, opacity)
    )
}

fn shadow(element: &Element, opacity: f64) -> String {
    element.shadow.as_ref().map_or_else(String::new, |shadow| {
        format!(
            r#"<a:effectLst><a:outerShdw blurRad="{}" dist="{}" dir="{}" algn="ctr" rotWithShape="0">{}</a:outerShdw></a:effectLst>"#,
            emu(shadow.blur),
            emu(shadow.x.hypot(shadow.y)),
            (shadow.y.atan2(shadow.x).to_degrees().rem_euclid(360.0) * 60_000.0).round() as i64 % 21_600_000,
            color(&shadow.color, opacity)
        )
    })
}

/// How much to cut from each side of a picture so that it fills a box.
fn cut(crop: Option<&Crop>, ratio: f64, w: f64, h: f64) -> String {
    let crop = crop.cloned().unwrap_or(Crop {
        x: 0.5,
        y: 0.5,
        zoom: 1.0,
    });
    let zoom = crop.zoom.max(1.0);
    let (iw, ih) = if ratio > w / h {
        (h * zoom * ratio, h * zoom)
    } else {
        (w * zoom, w * zoom / ratio)
    };
    let part = |hidden: f64, from: f64| (hidden.max(0.0) * from * 100_000.0).round() as i64;
    let (hidden_w, hidden_h) = (1.0 - w / iw, 1.0 - h / ih);
    format!(
        r#"<a:srcRect l="{}" t="{}" r="{}" b="{}"/>"#,
        part(hidden_w, crop.x),
        part(hidden_h, crop.y),
        part(hidden_w, 1.0 - crop.x),
        part(hidden_h, 1.0 - crop.y)
    )
}

fn blip(id: &str, opacity: f64) -> String {
    if opacity < 0.999 {
        format!(
            r#"<a:blip r:embed="{id}"><a:alphaModFix amt="{}"/></a:blip>"#,
            (opacity * 100_000.0).round()
        )
    } else {
        format!(r#"<a:blip r:embed="{id}"/>"#)
    }
}

struct Paragraph<'a> {
    level: usize,
    runs: Vec<(String, &'a Run)>,
}

fn paragraphs(runs: &[Run]) -> Vec<Paragraph<'_>> {
    let mut found = vec![Paragraph {
        level: 0,
        runs: Vec::new(),
    }];
    for run in runs {
        for (index, part) in run.text.split('\n').enumerate() {
            if index > 0 {
                found.push(Paragraph {
                    level: 0,
                    runs: Vec::new(),
                });
            }
            let last = found.last_mut().expect("starts with one");
            let mut part = part;
            if last.runs.iter().all(|(text, _)| text.is_empty()) {
                let words = part.trim_start_matches('\t');
                last.level = (last.level + part.len() - words.len()).min(8);
                part = words;
            }
            // Empty parts are kept, as they give an empty line its height.
            last.runs.push((part.to_owned(), run));
        }
    }
    found
}

fn letters(tag: &str, run: Option<&Run>, base: &TextBase, opacity: f64) -> String {
    let size = run.and_then(|run| run.size).unwrap_or(base.size);
    let mut out = format!(r#"<a:{tag} lang="en-US" sz="{}""#, points(size).clamp(100, 400_000));
    let flag = |own: Option<bool>, base: bool| own.unwrap_or(base);
    if run.and_then(|run| run.weight).unwrap_or(base.weight) >= 600 {
        out += r#" b="1""#;
    }
    if flag(run.and_then(|run| run.italic), base.italic) {
        out += r#" i="1""#;
    }
    if flag(run.and_then(|run| run.underline), base.underline) {
        out += r#" u="sng""#;
    }
    if flag(run.and_then(|run| run.strike), base.strike) {
        out += r#" strike="sngStrike""#;
    }
    if base.uppercase {
        out += r#" cap="all""#;
    }
    if base.letter_spacing != 0.0 {
        let _ = write!(out, r#" spc="{}""#, points(base.letter_spacing * size));
    }
    let font = escape(run.and_then(|run| run.font.as_deref()).unwrap_or(&base.font));
    let ink = run.and_then(|run| run.color.as_deref()).unwrap_or(&base.color);
    let _ = write!(
        out,
        r#" dirty="0"><a:solidFill>{}</a:solidFill><a:latin typeface="{font}"/><a:ea typeface="{font}"/><a:cs typeface="{font}"/></a:{tag}>"#,
        color(ink, opacity)
    );
    out
}

fn text(runs: &[Run], base: &TextBase, opacity: f64) -> String {
    let align = match base.align {
        Align::Left => "l",
        Align::Center => "ctr",
        Align::Right => "r",
        Align::Justify => "just",
    };
    let mut out = String::new();
    for paragraph in paragraphs(runs) {
        let size = paragraph
            .runs
            .iter()
            .filter(|(text, _)| !text.is_empty())
            .map(|(_, run)| run.size.unwrap_or(base.size))
            .fold(0.0, f64::max);
        let size = if size > 0.0 { size } else { base.size };
        let is_empty = paragraph.runs.iter().all(|(text, _)| text.trim().is_empty());
        let step = size * compasify_design::INDENT;
        let list = base.list.filter(|_| !is_empty);
        let depth = paragraph.level as f64 + if list.is_some() { 1.0 } else { 0.0 };
        let _ = write!(
            out,
            r#"<a:p><a:pPr marL="{}" indent="{}" lvl="{}" algn="{align}"><a:lnSpc><a:spcPts val="{}"/></a:lnSpc><a:spcBef><a:spcPts val="0"/></a:spcBef><a:spcAft><a:spcPts val="0"/></a:spcAft>{}</a:pPr>"#,
            emu(step * depth),
            if list.is_some() { -emu(step) } else { 0 },
            paragraph.level,
            points(size * base.line_height).clamp(0, 158_400),
            match list {
                None => "<a:buNone/>",
                Some(List::Number) => r#"<a:buFont typeface="+mj-lt"/><a:buAutoNum type="arabicPeriod"/>"#,
                Some(List::Check) => r#"<a:buFont typeface="Segoe UI Symbol"/><a:buChar char="✓"/>"#,
                Some(List::Bullet) if paragraph.level % 2 == 1 => r#"<a:buFont typeface="Arial"/><a:buChar char="–"/>"#,
                Some(List::Bullet) => r#"<a:buFont typeface="Arial"/><a:buChar char="•"/>"#,
            }
        );
        let mut last = None;
        for (words, run) in &paragraph.runs {
            last = Some(*run);
            if !words.is_empty() {
                let _ = write!(
                    out,
                    "<a:r>{}<a:t>{}</a:t></a:r>",
                    letters("rPr", Some(run), base, opacity),
                    escape(words)
                );
            }
        }
        if paragraph.runs.iter().all(|(text, _)| text.is_empty()) {
            out += &letters("endParaRPr", last, base, opacity);
        }
        out += "</a:p>";
    }
    out
}

impl Deck<'_> {
    fn part(&mut self, name: String, kind: &str, content: String) {
        let _ = write!(
            self.types,
            r#"<Override PartName="/{name}" ContentType="application/vnd.openxmlformats-officedocument.{kind}+xml"/>"#
        );
        self.files.push((name, content.into_bytes()));
    }

    fn links(&mut self, part: &str, links: &str) {
        let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
        let folder = if folder.is_empty() {
            String::new()
        } else {
            format!("{folder}/")
        };
        self.files.push((
            format!("{folder}_rels/{name}.rels"),
            format!(r#"{HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{links}</Relationships>"#)
                .into_bytes(),
        ));
    }

    /// The bytes of an asset PowerPoint can show as it is.
    fn picture<'b>(&'b self, source: &str) -> Option<(&'b [u8], &'static str)> {
        let bytes = self.assets.get(source.strip_prefix("asset:")?)?.as_slice();
        let extension = match bytes {
            [0x89, b'P', b'N', b'G', ..] => "png",
            [0xff, 0xd8, ..] => "jpeg",
            [b'G', b'I', b'F', ..] => "gif",
            _ => return None,
        };
        Some((bytes, extension))
    }

    fn media(&mut self, slide: &mut Slide, source: &str) -> Option<(String, f64)> {
        let (bytes, extension) = self.picture(source)?;
        let ratio = image_size(bytes)
            .filter(|(w, h)| *w > 0.0 && *h > 0.0)
            .map(|(w, h)| w / h)?;
        let known = self
            .media
            .iter()
            .find(|(of, _)| of == source)
            .map(|(_, name)| name.clone());
        let name = match known {
            Some(name) => name,
            None => {
                let bytes = bytes.to_vec();
                let name = self.add_media(extension, bytes);
                self.media.push((source.to_owned(), name.clone()));
                name
            }
        };
        Some((slide.link("image", &format!("../media/{name}"), false), ratio))
    }

    fn add_media(&mut self, extension: &str, bytes: Vec<u8>) -> String {
        let name = format!("image{}.{extension}", self.files.len() + 1);
        self.files.push((format!("ppt/media/{name}"), bytes));
        name
    }

    fn fill(&mut self, slide: &mut Slide, fill: Option<&Fill>, w: f64, h: f64, opacity: f64) -> String {
        match fill {
            None => "<a:noFill/>".to_owned(),
            Some(Fill::Color(value)) => format!("<a:solidFill>{}</a:solidFill>", color(value, opacity)),
            Some(Fill::Gradient(gradient)) => {
                let mut stops = String::new();
                for stop in &gradient.stops {
                    let _ = write!(
                        stops,
                        r#"<a:gs pos="{}">{}</a:gs>"#,
                        (stop.at.clamp(0.0, 1.0) * 100_000.0).round(),
                        color(&stop.color, opacity)
                    );
                }
                let way = match gradient.gradient {
                    GradientKind::Linear => format!(
                        r#"<a:lin ang="{}" scaled="0"/>"#,
                        (gradient.angle.rem_euclid(360.0) * 60_000.0).round() as i64 % 21_600_000
                    ),
                    GradientKind::Radial => {
                        r#"<a:path path="circle"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path>"#
                            .to_owned()
                    }
                };
                format!(r#"<a:gradFill rotWithShape="1"><a:gsLst>{stops}</a:gsLst>{way}</a:gradFill>"#)
            }
            Some(Fill::Image(image)) => match self.media(slide, &image.image) {
                Some((id, ratio)) => format!(
                    r#"<a:blipFill rotWithShape="1">{}{}<a:stretch><a:fillRect/></a:stretch></a:blipFill>"#,
                    blip(&id, image.opacity.unwrap_or(1.0) * opacity),
                    cut(None, ratio, w, h)
                ),
                None => "<a:noFill/>".to_owned(),
            },
        }
    }

    fn slide(&mut self, number: usize, page: &Page) -> Result<(), String> {
        let mut slide = Slide {
            links: String::new(),
            count: 0,
            next_id: 1,
        };
        slide.link("slideLayout", "../slideLayouts/slideLayout1.xml", false);
        let (w, h) = self.document.size_of(page);
        let mut background = String::new();
        let mut shapes = String::new();
        if (w, h) == (self.document.width, self.document.height) {
            // PowerPoint cannot show every kind of picture; the engine then draws the background.
            let is_foreign =
                matches!(&page.background, Some(Fill::Image(image)) if self.picture(&image.image).is_none());
            if is_foreign {
                let bare = Page {
                    elements: Vec::new(),
                    ..page.clone()
                };
                shapes += &self.drawn(&mut slide, &bare, &Element::default(), (0.0, 0.0, w, h), false)?;
            }
            let white = Fill::Color("#ffffff".to_owned());
            let fill = page.background.as_ref().filter(|_| !is_foreign).unwrap_or(&white);
            background = format!(
                "<p:bg><p:bgPr>{}<a:effectLst/></p:bgPr></p:bg>",
                self.fill(&mut slide, Some(fill), w, h, 1.0)
            );
            let visible: Vec<&Element> = page.elements.iter().filter(|element| !element.hidden).collect();
            for items in visible.chunk_by(|a, b| a.group.is_some() && a.group == b.group) {
                shapes += &self.group(&mut slide, items)?;
            }
        } else {
            // All slides of a file have one size, so a page of another size is shown whole.
            let scale = (self.document.width / w).min(self.document.height / h);
            let (pw, ph) = (w * scale, h * scale);
            let at = (
                (self.document.width - pw) / 2.0,
                (self.document.height - ph) / 2.0,
                pw,
                ph,
            );
            shapes = self.drawn(&mut slide, page, &Element::default(), at, false)?;
        }
        let part = format!("ppt/slides/slide{number}.xml");
        let name = if page.name.is_empty() {
            String::new()
        } else {
            format!(r#" name="{}""#, escape(&page.name))
        };
        if !page.notes.trim().is_empty() {
            slide.link("notesSlide", &format!("../notesSlides/notesSlide{number}.xml"), false);
            self.notes(number, &page.notes);
        }
        self.part(
            part.clone(),
            "presentationml.slide",
            format!(
                r#"{HEAD}<p:sld {SPACES}><p:cSld{name}>{background}<p:spTree>{EMPTY_TREE}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#
            ),
        );
        self.links(&part, &slide.links);
        Ok(())
    }

    fn notes(&mut self, number: usize, notes: &str) {
        let words: String = notes
            .split('\n')
            .map(|line| {
                if line.is_empty() {
                    r#"<a:p><a:endParaRPr lang="en-US"/></a:p>"#.to_owned()
                } else {
                    format!(
                        r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>{}</a:t></a:r></a:p>"#,
                        escape(line)
                    )
                }
            })
            .collect();
        let part = format!("ppt/notesSlides/notesSlide{number}.xml");
        self.part(
            part.clone(),
            "presentationml.notesSlide",
            format!(
                r#"{HEAD}<p:notes {SPACES}><p:cSld><p:spTree>{EMPTY_TREE}<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{words}</p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"#
            ),
        );
        self.links(
            &part,
            &format!(
                r#"<Relationship Id="rId1" Type="{KINDS}/notesMaster" Target="../notesMasters/notesMaster1.xml"/><Relationship Id="rId2" Type="{KINDS}/slide" Target="../slides/slide{number}.xml"/>"#
            ),
        );
    }

    fn group(&mut self, slide: &mut Slide, items: &[&Element]) -> Result<String, String> {
        let mut shapes = String::new();
        for element in items {
            shapes += &self.element(slide, element)?;
        }
        if items.len() < 2 {
            return Ok(shapes);
        }
        let [left, top, right, bottom] = items
            .iter()
            .map(|element| element.bounds())
            .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
            .expect("not empty");
        slide.next_id += 1;
        let (x, y, w, h) = (emu(left), emu(top), emu(right - left), emu(bottom - top));
        Ok(format!(
            r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="{id}" name="Group {id}"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/><a:chOff x="{x}" y="{y}"/><a:chExt cx="{w}" cy="{h}"/></a:xfrm></p:grpSpPr>{shapes}</p:grpSp>"#,
            id = slide.next_id
        ))
    }

    fn element(&mut self, slide: &mut Slide, element: &Element) -> Result<String, String> {
        let opacity = element.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
        let is_plain = element.blend.is_none_or(|blend| blend == Blend::Normal);
        let has_foreign_fill =
            matches!(&element.fill, Some(Fill::Image(image)) if self.picture(&image.image).is_none());
        let written = match element.kind {
            _ if !is_plain || has_foreign_fill => None,
            Kind::Text if element.effect.is_none() && !is_curved(element) => {
                Some(self.text_box(slide, element, opacity))
            }
            Kind::Shape => Some(self.shape(slide, element, opacity)),
            Kind::Line => Some(Self::connector(slide, element, opacity)),
            Kind::Path => self.path(slide, element, opacity),
            Kind::Image if element.src.is_none() => return Ok(String::new()),
            Kind::Image if element.filter.is_none() => self.image(slide, element, opacity),
            Kind::Table if element.rotation == 0.0 && opacity > 0.999 && element.shadow.is_none() => {
                Some(self.table(slide, element))
            }
            Kind::Chart if chart::can_write(element) && element.rotation == 0.0 && opacity > 0.999 => {
                Some(self.chart(slide, element)?)
            }
            _ => None,
        };
        match written {
            Some(written) => Ok(written),
            None => self.as_picture(slide, element),
        }
    }

    fn body(&self, element: &Element, insets: [f64; 4], opacity: f64) -> String {
        let runs = element.text_runs();
        let base = TextBase::of(element);
        // The same font may be a little wider elsewhere; one line then stays one line.
        let is_short = text_of(element, self.fonts)
            .is_some_and(|(laid, ..)| laid.lines.len() <= paragraphs(&runs).len() && base.align != Align::Justify);
        let anchor = match (element.kind, element.valign.unwrap_or_default()) {
            (Kind::Text, _) | (_, VAlign::Top) => "t",
            (_, VAlign::Middle) => "ctr",
            (_, VAlign::Bottom) => "b",
        };
        let [left, top, right, bottom] = insets.map(emu);
        format!(
            r#"<p:txBody><a:bodyPr wrap="{}" lIns="{left}" tIns="{top}" rIns="{right}" bIns="{bottom}" anchor="{anchor}" rtlCol="0"><a:noAutofit/></a:bodyPr><a:lstStyle/>{}</p:txBody>"#,
            if is_short { "none" } else { "square" },
            text(&runs, &base, opacity)
        )
    }

    fn text_box(&mut self, slide: &mut Slide, element: &Element, opacity: f64) -> String {
        format!(
            r#"<p:sp><p:nvSpPr>{}<p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>{}</p:sp>"#,
            slide.name(element),
            place("a:xfrm", element),
            self.body(element, [0.0; 4], opacity)
        )
    }

    fn shape(&mut self, slide: &mut Slide, element: &Element, opacity: f64) -> String {
        let name = element.shape.as_deref().unwrap_or("rect");
        let (w, h) = (element.w, element.h);
        let fill = self.fill(slide, element.fill.as_ref(), w, h, opacity);
        let body = if element.has_text() {
            let [left, top, right, bottom] = text_margins(name);
            let padding = element.padding.unwrap_or(TextBase::of(element).size * 0.4);
            let insets = [
                left * w + padding,
                top * h + padding,
                right * w + padding,
                bottom * h + padding,
            ];
            self.body(element, self.own_margins(name, insets, w, h), opacity)
        } else {
            String::new()
        };
        format!(
            "<p:sp><p:nvSpPr>{}<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{}{}{fill}{}{}</p:spPr>{body}</p:sp>",
            slide.name(element),
            place("a:xfrm", element),
            geometry(name, w, h, element.radius.unwrap_or_default()),
            line(element.stroke.as_ref(), opacity, None),
            shadow(element, opacity)
        )
    }

    /// PowerPoint keeps text away from the corners of its own shapes; that room is not added twice.
    fn own_margins(&self, name: &str, insets: [f64; 4], w: f64, h: f64) -> [f64; 4] {
        let known = match name {
            "ellipse" => [0.1464 * w, 0.1464 * h, 0.1464 * w, 0.1464 * h],
            "diamond" => [0.25 * w, 0.25 * h, 0.25 * w, 0.25 * h],
            "triangle" => [0.25 * w, 0.5 * h, 0.25 * w, 0.0],
            "right_triangle" => [w / 12.0, h * 7.0 / 12.0, w * 5.0 / 12.0, h / 12.0],
            "pill" => [0.1464 * w.min(h); 4],
            _ => [0.0; 4],
        };
        std::array::from_fn(|side| (insets[side] - known[side]).max(0.0))
    }

    fn connector(slide: &mut Slide, element: &Element, opacity: f64) -> String {
        let fallback = Stroke {
            color: "#111827".to_owned(),
            width: 2.0,
            dash: None,
        };
        let stroke = element.stroke.as_ref().unwrap_or(&fallback);
        let mut element = element.clone();
        let preset = match element.route.unwrap_or_default() {
            Route::Straight => {
                element.y += element.h / 2.0;
                element.h = 0.0;
                "line"
            }
            Route::Elbow => "bentConnector3",
            Route::Curve => "curvedConnector3",
        };
        let ends = (element.start.unwrap_or_default(), element.end.unwrap_or_default());
        format!(
            r#"<p:cxnSp><p:nvCxnSpPr>{}<p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr>{}<a:prstGeom prst="{preset}"><a:avLst/></a:prstGeom>{}{}</p:spPr></p:cxnSp>"#,
            slide.name(&element),
            place("a:xfrm", &element),
            line(Some(stroke), opacity, Some(ends)),
            shadow(&element, opacity)
        )
    }

    fn path(&mut self, slide: &mut Slide, element: &Element, opacity: f64) -> Option<String> {
        let [w, h] = element.view?;
        let steps = path::parse(element.d.as_deref()?)?;
        let fill = self.fill(slide, element.fill.as_ref(), element.w, element.h, opacity);
        Some(format!(
            "<p:sp><p:nvSpPr>{}<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{}{}{fill}{}{}</p:spPr></p:sp>",
            slide.name(element),
            place("a:xfrm", element),
            path::to_geometry(&steps, w, h),
            line(element.stroke.as_ref(), opacity, None),
            shadow(element, opacity)
        ))
    }

    fn image(&mut self, slide: &mut Slide, element: &Element, opacity: f64) -> Option<String> {
        let (id, ratio) = self.media(slide, element.src.as_deref()?)?;
        let mut element = element.clone();
        let source = if element.fit == Some(Fit::Contain) {
            let (w, h) = if ratio > element.w / element.h {
                (element.w, element.w / ratio)
            } else {
                (element.h * ratio, element.h)
            };
            element.x += (element.w - w) / 2.0;
            element.y += (element.h - h) / 2.0;
            (element.w, element.h) = (w, h);
            String::new()
        } else {
            cut(element.crop.as_ref(), ratio, element.w, element.h)
        };
        let name = element.shape.as_deref().unwrap_or("rect");
        Some(format!(
            "<p:pic><p:nvPicPr>{}<p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill>{}{source}<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}{}{}{}</p:spPr></p:pic>",
            slide.name(&element),
            blip(&id, opacity),
            place("a:xfrm", &element),
            geometry(name, element.w, element.h, element.radius.unwrap_or_default()),
            line(element.stroke.as_ref(), opacity, None),
            shadow(&element, opacity)
        ))
    }

    fn table(&mut self, slide: &mut Slide, element: &Element) -> String {
        let (columns, heights) = table_grid(element, self.fonts);
        let base = TextBase::of(element);
        let padding = element.padding.unwrap_or(base.size * CELL_PADDING);
        let has_header = element.header == Some(true);
        let table_fill = match &element.fill {
            Some(Fill::Color(color)) => Some(color.clone()),
            Some(Fill::Gradient(gradient)) => gradient.stops.first().map(|stop| stop.color.clone()),
            _ => None,
        };
        let sides: String = ["lnL", "lnR", "lnT", "lnB"]
            .iter()
            .map(|side| {
                line(element.stroke.as_ref(), 1.0, None)
                    .replace("<a:ln", &format!("<a:{side}"))
                    .replace("</a:ln>", &format!("</a:{side}>"))
            })
            .collect();
        let mut rows = String::new();
        for (row, cells) in element.rows.iter().flatten().enumerate() {
            let _ = write!(rows, r#"<a:tr h="{}">"#, emu(heights[row]));
            let is_header = has_header && row == 0;
            for column in 0..columns.len() {
                let cell = cells.get(column).cloned().unwrap_or_default();
                let mut look = base.clone();
                if is_header {
                    look.weight = look.weight.max(700);
                    look.color = element.header_color.clone().unwrap_or_else(|| "#ffffff".to_owned());
                }
                look.weight = cell.weight.unwrap_or(look.weight);
                look.color = cell.color.unwrap_or(look.color);
                look.align = cell.align.unwrap_or(look.align);
                let fill = cell
                    .fill
                    .or_else(|| {
                        if is_header {
                            Some(element.header_fill.clone().unwrap_or_else(|| "#1f2937".to_owned()))
                        } else if (row + usize::from(!has_header)) % 2 == 0 {
                            element.stripe.clone()
                        } else {
                            None
                        }
                    })
                    .or_else(|| table_fill.clone());
                let runs = [Run {
                    text: cell.text,
                    ..Run::default()
                }];
                let _ = write!(
                    rows,
                    r#"<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>{}</a:txBody><a:tcPr marL="{m}" marR="{m}" marT="{v}" marB="{v}" anchor="ctr">{sides}{}</a:tcPr></a:tc>"#,
                    text(&runs, &look, 1.0),
                    fill.map_or_else(|| "<a:noFill/>".to_owned(), |fill| solid(&fill)),
                    m = emu(padding),
                    v = emu(padding * 0.7)
                );
            }
            rows += "</a:tr>";
        }
        let grid: String = columns
            .iter()
            .map(|width| format!(r#"<a:gridCol w="{}"/>"#, emu(*width)))
            .collect();
        format!(
            r#"<p:graphicFrame><p:nvGraphicFramePr>{}<p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>{}<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr{}/><a:tblGrid>{grid}</a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
            slide.name(element),
            place("p:xfrm", element),
            if has_header { r#" firstRow="1""# } else { "" }
        )
    }

    fn chart(&mut self, slide: &mut Slide, element: &Element) -> Result<String, String> {
        self.charts += 1;
        let number = self.charts;
        let part = format!("ppt/charts/chart{number}.xml");
        self.part(part.clone(), "drawingml.chart", chart::write(element));
        self.links(
            &part,
            &format!(r#"<Relationship Id="rId1" Type="{KINDS}/package" Target="../embeddings/chart{number}.xlsx"/>"#),
        );
        self.files
            .push((format!("ppt/embeddings/chart{number}.xlsx"), chart::workbook(element)?));
        let id = slide.link("chart", &format!("../charts/chart{number}.xml"), false);
        Ok(format!(
            r#"<p:graphicFrame><p:nvGraphicFramePr>{}<p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>{}<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="{id}"/></a:graphicData></a:graphic></p:graphicFrame>"#,
            slide.name(element),
            place("p:xfrm", element)
        ))
    }

    /// The element drawn by the engine, with room around it for shadows and effects.
    fn as_picture(&mut self, slide: &mut Slide, element: &Element) -> Result<String, String> {
        let around = element
            .shadow
            .as_ref()
            .map_or(0.0, |shadow| shadow.blur * 2.0 + shadow.x.abs().max(shadow.y.abs()))
            + if element.effect.is_some() || is_curved(element) {
                TextBase::of(element).size
            } else {
                0.0
            }
            + element.stroke.as_ref().map_or(0.0, |stroke| stroke.width)
            + 2.0;
        let [left, top, right, bottom] = element.bounds();
        // What lies far outside the slide is never seen and would only make the picture large.
        let (left, top) = (
            (left - around).max(-self.document.width),
            (top - around).max(-self.document.height),
        );
        let (w, h) = (
            (right + around).min(self.document.width * 2.0) - left,
            (bottom + around).min(self.document.height * 2.0) - top,
        );
        if w < 1.0 || h < 1.0 {
            return Ok(String::new());
        }
        let page = Page {
            id: "x".to_owned(),
            width: Some(w),
            height: Some(h),
            elements: vec![Element {
                x: element.x - left,
                y: element.y - top,
                blend: None,
                ..element.clone()
            }],
            ..Page::default()
        };
        self.drawn(slide, &page, element, (left, top, w, h), true)
    }

    fn drawn(
        &mut self,
        slide: &mut Slide,
        page: &Page,
        of: &Element,
        (x, y, w, h): (f64, f64, f64, f64),
        transparent: bool,
    ) -> Result<String, String> {
        let bytes = png(self.document, page, self.fonts, self.assets, 2.0, transparent)?;
        let name = self.add_media("png", bytes);
        let id = slide.link("image", &format!("../media/{name}"), false);
        let at = Element {
            x,
            y,
            w,
            h,
            ..Element::default()
        };
        Ok(format!(
            r#"<p:pic><p:nvPicPr>{}<p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill>{}<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
            slide.name(of),
            blip(&id, 1.0),
            place("a:xfrm", &at)
        ))
    }

    fn theme(&mut self, number: usize) {
        let accents: String = (0..6)
            .map(|index| {
                let palette = &self.document.palette;
                let value = palette
                    .get(index)
                    .map_or(compasify_design::CHART_COLORS[index], String::as_str);
                let hex = color(value, 1.0);
                format!("<a:accent{n}>{hex}</a:accent{n}>", n = index + 1)
            })
            .collect();
        let font = escape(self.document.fonts().first().map_or(DEFAULT_FONT, String::as_str));
        let face = format!(r#"<a:latin typeface="{font}"/><a:ea typeface=""/><a:cs typeface=""/>"#);
        let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
        let edge = format!(r#"<a:ln w="9525">{fill}</a:ln>"#);
        self.part(
            format!("ppt/theme/theme{number}.xml"),
            "theme",
            format!(
                r#"{HEAD}<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Compasify"><a:themeElements><a:clrScheme name="Compasify"><a:dk1><a:srgbClr val="111827"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="374151"/></a:dk2><a:lt2><a:srgbClr val="F3F4F6"/></a:lt2>{accents}<a:hlink><a:srgbClr val="2563EB"/></a:hlink><a:folHlink><a:srgbClr val="7C3AED"/></a:folHlink></a:clrScheme><a:fontScheme name="Compasify"><a:majorFont>{face}</a:majorFont><a:minorFont>{face}</a:minorFont></a:fontScheme><a:fmtScheme name="Compasify"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{edge}{edge}{edge}</a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#
            ),
        );
    }

    fn finish(mut self) -> Result<Vec<u8>, String> {
        let slides = self.document.pages.len();
        let has_notes = self.document.pages.iter().any(|page| !page.notes.trim().is_empty());
        self.theme(1);
        let backdrop = r#"<p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg>"#;
        self.part(
            "ppt/slideMasters/slideMaster1.xml".to_owned(),
            "presentationml.slideMaster",
            format!(
                r#"{HEAD}<p:sldMaster {SPACES}><p:cSld>{backdrop}<p:spTree>{EMPTY_TREE}</p:spTree></p:cSld><p:clrMap {COLOR_MAP}/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle/><p:bodyStyle/><p:otherStyle/></p:txStyles></p:sldMaster>"#
            ),
        );
        self.links(
            "ppt/slideMasters/slideMaster1.xml",
            &format!(
                r#"<Relationship Id="rId1" Type="{KINDS}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="{KINDS}/theme" Target="../theme/theme1.xml"/>"#
            ),
        );
        self.part(
            "ppt/slideLayouts/slideLayout1.xml".to_owned(),
            "presentationml.slideLayout",
            format!(
                r#"{HEAD}<p:sldLayout {SPACES} type="blank" preserve="1"><p:cSld name="Blank"><p:spTree>{EMPTY_TREE}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#
            ),
        );
        self.links(
            "ppt/slideLayouts/slideLayout1.xml",
            &format!(
                r#"<Relationship Id="rId1" Type="{KINDS}/slideMaster" Target="../slideMasters/slideMaster1.xml"/>"#
            ),
        );
        let mut links = format!(
            r#"<Relationship Id="rId1" Type="{KINDS}/slideMaster" Target="slideMasters/slideMaster1.xml"/><Relationship Id="rId2" Type="{KINDS}/theme" Target="theme/theme1.xml"/>"#
        );
        let mut notes = "";
        if has_notes {
            self.theme(2);
            self.part(
                "ppt/notesMasters/notesMaster1.xml".to_owned(),
                "presentationml.notesMaster",
                format!(
                    r#"{HEAD}<p:notesMaster {SPACES}><p:cSld>{backdrop}<p:spTree>{EMPTY_TREE}<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg" idx="2"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="1143000"/><a:ext cx="5486400" cy="3086100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln w="12700"><a:solidFill><a:prstClr val="black"/></a:solidFill></a:ln></p:spPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" sz="quarter" idx="3"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="4400550"/><a:ext cx="5486400" cy="3600450"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp></p:spTree></p:cSld><p:clrMap {COLOR_MAP}/></p:notesMaster>"#
                ),
            );
            self.links(
                "ppt/notesMasters/notesMaster1.xml",
                &format!(r#"<Relationship Id="rId1" Type="{KINDS}/theme" Target="../theme/theme2.xml"/>"#),
            );
            let _ = write!(
                links,
                r#"<Relationship Id="rId3" Type="{KINDS}/notesMaster" Target="notesMasters/notesMaster1.xml"/>"#
            );
            notes = r#"<p:notesMasterIdLst><p:notesMasterId r:id="rId3"/></p:notesMasterIdLst>"#;
        }
        let mut list = String::new();
        for number in 1..=slides {
            let _ = write!(
                links,
                r#"<Relationship Id="rId{}" Type="{KINDS}/slide" Target="slides/slide{number}.xml"/>"#,
                number + 10
            );
            let _ = write!(list, r#"<p:sldId id="{}" r:id="rId{}"/>"#, number + 255, number + 10);
        }
        self.part(
            "ppt/presentation.xml".to_owned(),
            "presentationml.presentation.main",
            format!(
                r#"{HEAD}<p:presentation {SPACES} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>{notes}<p:sldIdLst>{list}</p:sldIdLst><p:sldSz cx="{}" cy="{}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#,
                emu(self.document.width),
                emu(self.document.height)
            ),
        );
        self.links("ppt/presentation.xml", &links);
        self.links(
            "",
            &format!(r#"<Relationship Id="rId1" Type="{KINDS}/officeDocument" Target="ppt/presentation.xml"/>"#),
        );
        let types = format!(
            r#"{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="gif" ContentType="image/gif"/><Default Extension="xlsx" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"/>{}</Types>"#,
            self.types
        );
        let failed = |error: &dyn std::fmt::Display| format!("The PowerPoint file could not be written: {error}");
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in std::iter::once(("[Content_Types].xml".to_owned(), types.into_bytes())).chain(self.files)
        {
            let is_packed = [".png", ".jpeg", ".gif", ".xlsx"].iter().any(|end| name.ends_with(end));
            let options = zip::write::SimpleFileOptions::default().compression_method(if is_packed {
                zip::CompressionMethod::Stored
            } else {
                zip::CompressionMethod::Deflated
            });
            archive.start_file(name, options).map_err(|error| failed(&error))?;
            archive.write_all(&content).map_err(|error| failed(&error))?;
        }
        Ok(archive.finish().map_err(|error| failed(&error))?.into_inner())
    }
}
