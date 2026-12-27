//! Breaks text into lines and draws it as outlines, so a design looks the same everywhere.

use std::collections::BTreeSet;
use std::fmt::Write;

use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use rustybuzz::{Direction, UnicodeBuffer};

use crate::chart::readable_on;
use crate::fonts::{Chosen, Fonts};
use crate::model::{Align, DEFAULT_FONT, Element, Fill, Kind, List, Run};
use crate::svg::{num, rgba};

pub const DEFAULT_SIZE: f64 = 24.0;
pub const DEFAULT_LINE_HEIGHT: f64 = 1.35;
pub const DEFAULT_COLOR: &str = "#111827";
/// How far a list or a tab moves text in, as a multiple of the font size.
pub const INDENT: f64 = 1.4;

/// The look of a whole text before its runs change parts of it.
#[derive(Clone, Debug)]
pub struct Base {
    pub font: String,
    pub size: f64,
    pub weight: u16,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub uppercase: bool,
    pub color: String,
    pub align: Align,
    pub line_height: f64,
    pub letter_spacing: f64,
    pub list: Option<List>,
}

impl Default for Base {
    fn default() -> Self {
        Self {
            font: DEFAULT_FONT.to_owned(),
            size: DEFAULT_SIZE,
            weight: 400,
            italic: false,
            underline: false,
            strike: false,
            uppercase: false,
            color: DEFAULT_COLOR.to_owned(),
            align: Align::Left,
            line_height: DEFAULT_LINE_HEIGHT,
            letter_spacing: 0.0,
            list: None,
        }
    }
}

impl Base {
    pub fn of(element: &Element) -> Self {
        let mut fallback = Self::default();
        let mut align = Align::Left;
        if element.kind == Kind::Shape {
            align = Align::Center;
            if let Some(color) = element.fill.as_ref().and_then(Fill::color)
                && rgba(color).is_some_and(|[.., alpha]| alpha > 0.5)
            {
                fallback.color = readable_on(color).to_owned();
            }
        }
        Self {
            font: element.font.clone().unwrap_or(fallback.font),
            size: element.size.unwrap_or(fallback.size),
            weight: element.weight.unwrap_or(fallback.weight),
            italic: element.italic.unwrap_or_default(),
            underline: element.underline.unwrap_or_default(),
            strike: element.strike.unwrap_or_default(),
            uppercase: element.uppercase.unwrap_or_default(),
            color: element.color.clone().unwrap_or(fallback.color),
            align: element.align.unwrap_or(align),
            line_height: element.line_height.unwrap_or(fallback.line_height),
            letter_spacing: element.letter_spacing.unwrap_or_default(),
            list: element.list,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Style {
    font: Option<Chosen>,
    size: f64,
    weight: u16,
    underline: bool,
    strike: bool,
    color: String,
}

struct Glyph {
    id: u16,
    font: Chosen,
    /// Which style in `Layout::styles` it is drawn with.
    style: usize,
    x: f64,
    advance: f64,
    dx: f64,
    dy: f64,
    is_space: bool,
    /// A line may end before this glyph.
    can_break: bool,
    /// Starts a character; a character is never cut in two.
    starts: bool,
    /// The characters it stands for, on the first glyph of them.
    text: Box<str>,
}

pub struct Line {
    pub x: f64,
    pub top: f64,
    pub height: f64,
    pub baseline: f64,
    pub width: f64,
    pub text: String,
    glyphs: Vec<Glyph>,
}

pub struct Layout {
    pub lines: Vec<Line>,
    /// The widest line, with its indent.
    pub width: f64,
    pub height: f64,
    /// Characters that no font here can draw.
    pub missing: BTreeSet<char>,
    /// A word was wider than the box and continues on the next line.
    pub cuts_words: bool,
    styles: Vec<Style>,
}

/// Lays out `runs` in `width`, or on one line per paragraph when there is no width.
pub fn layout(runs: &[Run], base: &Base, width: Option<f64>, fonts: &Fonts) -> Layout {
    let mut result = Layout {
        lines: Vec::new(),
        width: 0.0,
        height: 0.0,
        missing: BTreeSet::new(),
        cuts_words: false,
        styles: runs.iter().map(|run| style_of(run, base, fonts)).collect(),
    };
    if result.styles.is_empty() {
        result.styles.push(style_of(&Run::default(), base, fonts));
    }

    let mut paragraphs: Vec<Vec<(char, usize)>> = vec![Vec::new()];
    for (index, run) in runs.iter().enumerate() {
        for ch in run.text.chars().filter(|ch| *ch != '\r') {
            if ch == '\n' {
                paragraphs.push(Vec::new());
            } else if base.uppercase {
                let last = paragraphs.last_mut().expect("starts with one");
                last.extend(ch.to_uppercase().map(|upper| (upper, index)));
            } else {
                paragraphs.last_mut().expect("starts with one").push((ch, index));
            }
        }
    }

    let mut number = 0;
    let mut last_style = 0;
    for paragraph in paragraphs {
        let tabs = paragraph.iter().take_while(|(ch, _)| *ch == '\t').count();
        let paragraph = &paragraph[tabs..];
        let style = paragraph.first().map_or(last_style, |(_, style)| *style);
        last_style = paragraph.last().map_or(style, |(_, style)| *style);
        let step = result.styles[style].size * INDENT;
        let marker = base.list.filter(|_| !paragraph.is_empty()).map(|list| match list {
            List::Bullet if tabs % 2 == 1 => "–".to_owned(),
            List::Bullet => "•".to_owned(),
            List::Check => "✓".to_owned(),
            List::Number => {
                number += 1;
                format!("{number}.")
            }
        });
        let indent = step * (tabs as f64 + if base.list.is_some() { 1.0 } else { 0.0 });

        let glyphs = shape(paragraph, base, fonts, &mut result);
        let room = width.map(|width| (width - indent).max(1.0));
        let first = result.lines.len();
        let broken = break_lines(glyphs, room, &mut result.cuts_words);
        let count = broken.len();
        for (index, glyphs) in broken.into_iter().enumerate() {
            push_line(
                &mut result,
                glyphs,
                style,
                base,
                fonts,
                indent,
                room,
                index + 1 == count,
            );
        }
        if let Some(marker) = marker {
            let marker: Vec<(char, usize)> = marker.chars().map(|ch| (ch, style)).collect();
            let mut glyphs = shape(&marker, base, fonts, &mut result);
            place(&mut glyphs);
            let line = &mut result.lines[first];
            let shift = line.glyphs.first().map_or(0.0, |glyph| glyph.x) - step;
            for glyph in &mut glyphs {
                glyph.x += shift;
            }
            line.glyphs.splice(0..0, glyphs);
        }
    }
    result
}

fn style_of(run: &Run, base: &Base, fonts: &Fonts) -> Style {
    let weight = run.weight.unwrap_or(base.weight);
    let italic = run.italic.unwrap_or(base.italic);
    let family = run.font.as_deref().unwrap_or(&base.font);
    Style {
        font: fonts
            .choose(family, weight, italic)
            .or_else(|| fonts.choose(DEFAULT_FONT, weight, italic)),
        size: run.size.unwrap_or(base.size),
        weight,
        underline: run.underline.unwrap_or(base.underline),
        strike: run.strike.unwrap_or(base.strike),
        color: run.color.clone().unwrap_or_else(|| base.color.clone()),
    }
}

/// Turns a paragraph into glyphs, one stretch of the same font and style at a time.
fn shape(chars: &[(char, usize)], base: &Base, fonts: &Fonts, result: &mut Layout) -> Vec<Glyph> {
    let mut chosen: Vec<(char, usize, Chosen)> = Vec::with_capacity(chars.len());
    for &(ch, style) in chars {
        let Some(wanted) = result.styles[style].font else {
            continue;
        };
        // An accent stays with the letter it sits on.
        let joins = matches!(ch, '\u{300}'..='\u{36f}' | '\u{200d}' | '\u{fe0f}');
        let font = match chosen.last() {
            Some((_, before, font)) if joins && *before == style => Some(*font),
            _ => fonts.for_char(wanted, result.styles[style].weight, ch),
        };
        match font {
            Some(font) => chosen.push((ch, style, font)),
            None => {
                result.missing.insert(ch);
            }
        }
    }

    let mut glyphs = Vec::with_capacity(chosen.len());
    let mut before: Option<char> = None;
    for part in chosen.chunk_by(|a, b| a.1 == b.1 && a.2 == b.2) {
        let (_, style, font) = part[0];
        let size = result.styles[style].size;
        let face = fonts.face(font.file);
        let scale = size / f64::from(face.units_per_em());
        let text: String = part.iter().map(|(ch, ..)| *ch).collect();
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(&text);
        buffer.guess_segment_properties();
        buffer.set_direction(Direction::LeftToRight);
        let shaped = rustybuzz::shape(&face, &[], buffer);
        let mut cluster = None;
        let infos = shaped.glyph_infos();
        for (index, (info, position)) in infos.iter().zip(shaped.glyph_positions()).enumerate() {
            let ch = text[info.cluster as usize..].chars().next().unwrap_or(' ');
            let starts = cluster != Some(info.cluster);
            cluster = Some(info.cluster);
            let is_space = ch == ' ' || ch == '\t';
            let can_break = starts
                && before.is_some_and(|before| {
                    (matches!(before, ' ' | '\t' | '-' | '–' | '—' | '/' | '\u{200b}') && !is_space)
                        || is_ideograph(before)
                        || is_ideograph(ch)
                });
            if starts {
                before = Some(ch);
            }
            let mut advance = f64::from(position.x_advance) * scale;
            if starts {
                advance += base.letter_spacing * size;
            }
            glyphs.push(Glyph {
                id: u16::try_from(info.glyph_id).unwrap_or_default(),
                font,
                style,
                x: 0.0,
                advance,
                dx: f64::from(position.x_offset) * scale,
                dy: f64::from(position.y_offset) * scale,
                is_space,
                can_break,
                starts,
                text: if starts {
                    let end = infos[index..]
                        .iter()
                        .find(|next| next.cluster != info.cluster)
                        .map_or(text.len(), |next| next.cluster as usize);
                    text[info.cluster as usize..end].into()
                } else {
                    Box::default()
                },
            });
        }
    }
    glyphs
}

fn is_ideograph(ch: char) -> bool {
    matches!(ch, '\u{2e80}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}' | '\u{f900}'..='\u{faff}')
}

fn break_lines(glyphs: Vec<Glyph>, room: Option<f64>, cuts_words: &mut bool) -> Vec<Vec<Glyph>> {
    let Some(room) = room else {
        return vec![glyphs];
    };
    let mut cuts = Vec::new();
    let mut start = 0;
    let mut last_break = 0;
    let mut width = 0.0;
    let mut width_at_break = 0.0;
    for (index, glyph) in glyphs.iter().enumerate() {
        if glyph.can_break {
            last_break = index;
            width_at_break = width;
        }
        // Spaces hang over the edge. The small allowance keeps a text on its lines when it is laid
        // out again in exactly the width it was measured with.
        if !glyph.is_space && width + glyph.advance > room + 0.05 && index > start {
            if last_break > start {
                cuts.push(last_break);
                start = last_break;
                width -= width_at_break;
            } else if glyph.starts {
                cuts.push(index);
                start = index;
                width = 0.0;
                *cuts_words = true;
            }
            width_at_break = 0.0;
        }
        width += glyph.advance;
    }
    let mut lines = Vec::with_capacity(cuts.len() + 1);
    let mut rest = glyphs;
    for cut in cuts.into_iter().rev() {
        lines.push(rest.split_off(cut));
    }
    lines.push(rest);
    lines.reverse();
    lines
}

fn place(glyphs: &mut [Glyph]) -> f64 {
    let mut x = 0.0;
    for glyph in glyphs {
        glyph.x = x;
        x += glyph.advance;
    }
    x
}

#[allow(clippy::too_many_arguments)]
fn push_line(
    result: &mut Layout,
    mut glyphs: Vec<Glyph>,
    empty_style: usize,
    base: &Base,
    fonts: &Fonts,
    indent: f64,
    room: Option<f64>,
    is_last: bool,
) {
    let trailing = glyphs.iter().rev().take_while(|glyph| glyph.is_space).count();
    let drawn = glyphs.len() - trailing;
    place(&mut glyphs);
    let mut width = glyphs[..drawn].last().map_or(0.0, |glyph| {
        glyph.x + glyph.advance - base.letter_spacing * result.styles[glyph.style].size
    });

    // Every style asks for its own room around the baseline; the line takes the most.
    let mut above = f64::MIN;
    let mut below = f64::MIN;
    let mut used: Vec<(usize, Option<Chosen>)> = glyphs.iter().map(|g| (g.style, Some(g.font))).collect();
    if used.is_empty() {
        used.push((empty_style, result.styles[empty_style].font));
    }
    used.dedup();
    for (style, font) in used {
        let size = result.styles[style].size;
        let (ascent, descent) = font.map_or((0.8 * size, 0.2 * size), |font| {
            let face = fonts.face(font.file);
            let scale = size / f64::from(face.units_per_em());
            (f64::from(face.ascender()) * scale, -f64::from(face.descender()) * scale)
        });
        let spare = (size * base.line_height - ascent - descent) / 2.0;
        above = above.max(ascent + spare);
        below = below.max(descent + spare);
    }

    if let Some(room) = room {
        let left = room - width;
        let shift = match base.align {
            Align::Left | Align::Justify => 0.0,
            Align::Center => left / 2.0,
            Align::Right => left,
        };
        let gaps = glyphs[..drawn].iter().filter(|glyph| glyph.is_space).count();
        let stretch = if base.align == Align::Justify && !is_last && gaps > 0 {
            width = room;
            left.max(0.0) / gaps as f64
        } else {
            0.0
        };
        let mut extra = shift;
        for glyph in &mut glyphs {
            glyph.x += extra;
            if glyph.is_space {
                extra += stretch;
                glyph.advance += stretch;
            }
        }
    }

    glyphs.truncate(drawn);
    let x = glyphs.first().map_or(0.0, |glyph| glyph.x);
    result.lines.push(Line {
        x: x + indent,
        top: result.height,
        height: above + below,
        baseline: result.height + above,
        width,
        text: glyphs.iter().map(|glyph| &*glyph.text).collect(),
        glyphs: glyphs
            .into_iter()
            .map(|glyph| Glyph {
                x: glyph.x + indent,
                ..glyph
            })
            .collect(),
    });
    result.height += above + below;
    result.width = result.width.max(width + indent);
}

/// What a line says and the font it starts with, for text that can be selected in a PDF.
pub struct Spoken<'a> {
    pub text: &'a str,
    pub x: f64,
    pub baseline: f64,
    pub width: f64,
    pub size: f64,
    pub file: usize,
}

/// Everything drawn in one color.
pub struct Painted {
    pub color: String,
    pub d: String,
}

impl Layout {
    pub fn spoken(&self) -> impl Iterator<Item = Spoken<'_>> {
        self.lines.iter().filter_map(|line| {
            let first = line.glyphs.first()?;
            Some(Spoken {
                text: &line.text,
                x: line.x,
                baseline: line.baseline,
                width: line.width,
                size: self.styles[first.style].size,
                file: first.font.file,
            })
        })
    }

    /// The outlines, moved by `x` and `y`, one path for every color.
    pub fn paint(&self, fonts: &Fonts, x: f64, y: f64) -> Vec<Painted> {
        self.draw(fonts, |glyph_x, _, baseline| Place {
            x: x + glyph_x,
            y: y + baseline,
            angle: 0.0,
        })
    }

    /// The first line bent into an arc over `width`. Positive bends the ends down.
    pub fn paint_curved(&self, fonts: &Fonts, width: f64, bend: f64) -> Vec<Painted> {
        let Some(line) = self.lines.first() else {
            return Vec::new();
        };
        let arc = Arc::new(line, bend);
        let middle = line.x + line.width / 2.0;
        self.draw(fonts, |x, advance, baseline| {
            let along = x + advance / 2.0 - middle;
            let angle = along / arc.radius;
            let (sin, cos) = angle.sin_cos();
            // The point under the middle of the glyph; its origin sits half an advance before it.
            let (px, py) = if bend >= 0.0 {
                (arc.radius * sin, arc.radius * (1.0 - cos))
            } else {
                (arc.radius * sin, arc.radius * (cos - 1.0) + arc.drop)
            };
            let turn = if bend >= 0.0 { angle } else { -angle };
            let (turn_sin, turn_cos) = turn.sin_cos();
            Place {
                x: width / 2.0 + px - advance / 2.0 * turn_cos,
                y: baseline + py - advance / 2.0 * turn_sin,
                angle: turn,
            }
        })
    }

    pub fn curved_height(&self, bend: f64) -> f64 {
        self.lines
            .first()
            .map_or(self.height, |line| line.height + Arc::new(line, bend).drop)
    }

    fn draw(&self, fonts: &Fonts, place: impl Fn(f64, f64, f64) -> Place) -> Vec<Painted> {
        let mut painted: Vec<Painted> = Vec::new();
        for line in &self.lines {
            for part in line.glyphs.chunk_by(|a, b| a.font == b.font && a.style == b.style) {
                let style = &self.styles[part[0].style];
                let at = painted
                    .iter()
                    .position(|entry| entry.color == style.color)
                    .unwrap_or_else(|| {
                        painted.push(Painted {
                            color: style.color.clone(),
                            d: String::new(),
                        });
                        painted.len() - 1
                    });
                let d = &mut painted[at].d;
                let face = fonts.face(part[0].font.file);
                let scale = style.size / f64::from(face.units_per_em());
                for glyph in part.iter().filter(|glyph| !glyph.is_space) {
                    let mut pen = Pen {
                        d,
                        scale,
                        slant: if part[0].font.slant { 0.2 } else { 0.0 },
                        dx: glyph.dx,
                        dy: glyph.dy,
                        place: place(glyph.x, glyph.advance, line.baseline),
                    };
                    face.outline_glyph(GlyphId(glyph.id), &mut pen);
                }
                for (wanted, at) in [(style.underline, 0.13), (style.strike, -0.27)] {
                    let (Some(first), Some(last), true) = (part.first(), part.last(), wanted) else {
                        continue;
                    };
                    let from = place(first.x, 0.0, line.baseline);
                    let _ = write!(
                        d,
                        "M{} {}h{}v{}h-{}z",
                        num(from.x),
                        num(from.y + at * style.size),
                        num(last.x + last.advance - first.x),
                        num(style.size * 0.065),
                        num(last.x + last.advance - first.x),
                    );
                }
            }
        }
        painted.retain(|entry| !entry.d.is_empty());
        painted
    }
}

/// The circle that bent text runs along.
struct Arc {
    radius: f64,
    /// How much lower the ends are than the middle, or the other way around.
    drop: f64,
}

impl Arc {
    fn new(line: &Line, bend: f64) -> Self {
        let sweep = (bend.abs().clamp(1.0, 100.0) / 100.0) * 1.95 * std::f64::consts::PI;
        let radius = line.width.max(1.0) / sweep;
        Self {
            radius,
            drop: radius * (1.0 - (sweep / 2.0).cos()),
        }
    }
}

struct Place {
    x: f64,
    y: f64,
    angle: f64,
}

struct Pen<'a> {
    d: &'a mut String,
    scale: f64,
    slant: f64,
    dx: f64,
    dy: f64,
    place: Place,
}

impl Pen<'_> {
    fn point(&mut self, x: f32, y: f32) {
        let (x, y) = (f64::from(x) * self.scale + self.dx, f64::from(y) * self.scale + self.dy);
        let (x, y) = (x + y * self.slant, -y);
        let (sin, cos) = self.place.angle.sin_cos();
        let _ = write!(
            self.d,
            "{} {}",
            num(self.place.x + x * cos - y * sin),
            num(self.place.y + x * sin + y * cos)
        );
    }
}

impl OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.d.push('M');
        self.point(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.d.push('L');
        self.point(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.d.push('Q');
        self.point(x1, y1);
        self.d.push(' ');
        self.point(x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.d.push('C');
        self.point(x1, y1);
        self.d.push(' ');
        self.point(x2, y2);
        self.d.push(' ');
        self.point(x, y);
    }

    fn close(&mut self) {
        self.d.push('Z');
    }
}
