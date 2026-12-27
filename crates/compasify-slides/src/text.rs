//! Text of a slide: every paragraph takes its look from the slide, the layout and the master.

use compasify_design::{Align, Element, Fonts, Kind, List, Run, tidy_element};

use crate::POINT;
use crate::color::{Colors, color_in};
use crate::xml::{Links, Node};

const LEVELS: usize = 9;
/// Office spaces lines by the height of the font, which is about this much of its size.
const FONT_HEIGHT: f64 = 1.2;

#[derive(Clone, Debug)]
enum Space {
    /// A part of the line height.
    Part(f64),
    Points(f64),
}

impl Space {
    fn read(node: &Node) -> Option<Self> {
        if let Some(part) = node.child("spcPct") {
            return Some(Self::Part(part.num("val")? / 100_000.0));
        }
        Some(Self::Points(node.child("spcPts")?.num("val")? / 100.0))
    }

    fn pixels(&self, size: f64) -> f64 {
        match self {
            Self::Part(part) => part * size * FONT_HEIGHT,
            Self::Points(points) => points * POINT,
        }
    }
}

/// What a paragraph looks like so far; each level of the file fills in or replaces parts.
#[derive(Clone, Debug, Default)]
struct Style {
    align: Option<Align>,
    list: Option<Option<List>>,
    line: Option<Space>,
    before: Option<Space>,
    after: Option<Space>,
    /// Points.
    size: Option<f64>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    uppercase: Option<bool>,
    color: Option<String>,
    font: Option<String>,
    spacing: Option<f64>,
}

impl Style {
    fn paragraph(&mut self, node: &Node, look: &Look<'_>) {
        match node.attr("algn") {
            Some("l") => self.align = Some(Align::Left),
            Some("ctr") => self.align = Some(Align::Center),
            Some("r") => self.align = Some(Align::Right),
            Some("just" | "dist" | "justLow" | "thaiDist") => self.align = Some(Align::Justify),
            _ => {}
        }
        for child in &node.children {
            match child.name.as_str() {
                "buNone" => self.list = Some(None),
                "buAutoNum" => self.list = Some(Some(List::Number)),
                "buBlip" => self.list = Some(Some(List::Bullet)),
                "buChar" => {
                    let is_check = matches!(child.attr("char"), Some("ü" | "✓" | "✔" | "☑" | "þ"));
                    self.list = Some(Some(if is_check { List::Check } else { List::Bullet }));
                }
                "lnSpc" => self.line = Space::read(child).or(self.line.take()),
                "spcBef" => self.before = Space::read(child).or(self.before.take()),
                "spcAft" => self.after = Space::read(child).or(self.after.take()),
                "defRPr" => self.run(child, look),
                _ => {}
            }
        }
    }

    fn run(&mut self, node: &Node, look: &Look<'_>) {
        if let Some(size) = node.num("sz") {
            self.size = Some(size / 100.0);
        }
        self.bold = node.flag("b").or(self.bold);
        self.italic = node.flag("i").or(self.italic);
        if let Some(kind) = node.attr("u") {
            self.underline = Some(kind != "none");
        }
        if let Some(kind) = node.attr("strike") {
            self.strike = Some(kind != "noStrike");
        }
        if let Some(kind) = node.attr("cap") {
            self.uppercase = Some(kind == "all");
        }
        if let Some(spacing) = node.num("spc") {
            self.spacing = Some(spacing / 100.0);
        }
        if let Some(fill) = node.child("solidFill") {
            self.color = color_in(fill, look.colors).or(self.color.take());
        } else if let Some(fill) = node.child("gradFill")
            && let Some(first) = fill.at(&["gsLst", "gs"])
        {
            // Letters have one color here; the first of the gradient is the closest.
            self.color = color_in(first, look.colors).or(self.color.take());
        }
        if let Some(font) = node.child("latin").and_then(|font| font.attr("typeface")) {
            self.font = Some(look.font(font));
        }
    }
}

/// Where the texts of a slide take their names of colors and fonts from.
pub struct Look<'a> {
    pub colors: &'a Colors<'a>,
}

impl Look<'_> {
    fn font(&self, name: &str) -> String {
        let theme = self.colors.theme;
        match name {
            "+mj-lt" => theme.map(|theme| theme.headings.clone()).unwrap_or_default(),
            "+mn-lt" => theme.map(|theme| theme.body.clone()).unwrap_or_default(),
            name => name.to_owned(),
        }
    }
}

/// The styles a text starts from, for each level of indent.
#[derive(Clone)]
pub struct Styles([Style; LEVELS]);

impl Styles {
    pub fn new() -> Self {
        Self(std::array::from_fn(|_| Style::default()))
    }

    /// Puts a list style on top: `lstStyle`, `bodyStyle`, `defaultTextStyle` and so on.
    pub fn add(&mut self, node: Option<&Node>, look: &Look<'_>) {
        let Some(node) = node else { return };
        for (index, style) in self.0.iter_mut().enumerate() {
            if let Some(all) = node.child("defPPr") {
                style.paragraph(all, look);
            }
            if let Some(level) = node.child(&format!("lvl{}pPr", index + 1)) {
                style.paragraph(level, look);
            }
        }
    }

    pub fn set_color(&mut self, color: &str) {
        for style in &mut self.0 {
            style.color = Some(color.to_owned());
        }
    }

    pub fn set_font(&mut self, font: String) {
        for style in &mut self.0 {
            style.font = Some(font.clone());
        }
    }

    pub fn set_bold(&mut self) {
        for style in &mut self.0 {
            style.bold = Some(true);
        }
    }
}

/// How a text sits in its shape.
#[derive(Clone, Debug)]
pub struct Frame {
    /// Left, top, right and bottom, in pixels.
    pub insets: [f64; 4],
    /// 0 at the top, 0.5 in the middle and 1 at the bottom.
    pub anchor: f64,
    pub wraps: bool,
    /// Degrees the text itself is turned by.
    pub turn: f64,
    scale: f64,
    tighter: f64,
    is_centered: bool,
}

impl Frame {
    /// Later nodes win; they are the `bodyPr` of the master, the layout and the slide.
    pub fn read(nodes: &[&Node]) -> Self {
        let mut frame = Self {
            insets: [9.6, 4.8, 9.6, 4.8],
            anchor: 0.0,
            wraps: true,
            turn: 0.0,
            scale: 1.0,
            tighter: 0.0,
            is_centered: false,
        };
        for node in nodes {
            for (index, name) in ["lIns", "tIns", "rIns", "bIns"].iter().enumerate() {
                if let Some(inset) = node.num(name) {
                    frame.insets[index] = inset / crate::EMU;
                }
            }
            match node.attr("anchor") {
                Some("t") => frame.anchor = 0.0,
                Some("ctr") => frame.anchor = 0.5,
                Some("b") => frame.anchor = 1.0,
                _ => {}
            }
            match node.attr("wrap") {
                Some("none") => frame.wraps = false,
                Some("square") => frame.wraps = true,
                _ => {}
            }
            match node.attr("vert") {
                Some("vert" | "eaVert") => frame.turn = 90.0,
                Some("vert270") => frame.turn = 270.0,
                Some("horz") => frame.turn = 0.0,
                _ => {}
            }
            frame.is_centered = node.flag("anchorCtr").unwrap_or(frame.is_centered);
            if let Some(fit) = node.child("normAutofit") {
                frame.scale = fit.num("fontScale").map_or(1.0, |scale| scale / 100_000.0);
                frame.tighter = fit.num("lnSpcReduction").unwrap_or_default() / 100_000.0;
            }
        }
        frame
    }
}

struct Paragraph {
    style: Style,
    level: usize,
    runs: Vec<Run>,
}

impl Paragraph {
    fn is_empty(&self) -> bool {
        self.runs.iter().all(|run| run.text.trim().is_empty())
    }

    fn size(&self) -> f64 {
        let largest = self.runs.iter().filter_map(|run| run.size).fold(0.0, f64::max);
        if largest > 0.0 {
            largest
        } else {
            self.style.size.unwrap_or(18.0) * POINT
        }
    }
}

/// Fonts that look like common ones and can be shown to everyone.
fn substitute(name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    let has = |names: &[&str]| names.iter().any(|part| name.contains(part));
    if has(&["courier", "consolas", "mono", "menlo", "cascadia", "lucida console"]) {
        "JetBrains Mono"
    } else if has(&["times", "cambria", "garamond", "palatino", "book antiqua", "minion"]) {
        "EB Garamond"
    } else if has(&["georgia", "serif", "constantia", "century", "didot", "bodoni"]) && !has(&["sans"]) {
        "Lora"
    } else if has(&["impact", "bebas", "league gothic"]) {
        "Anton"
    } else if has(&["century gothic", "futura", "avenir", "poppins", "gilroy"]) {
        "Montserrat"
    } else if has(&["narrow", "condensed", "agency"]) {
        "Barlow Condensed"
    } else {
        // Arial, Calibri, Aptos, Helvetica, Segoe and everything unknown.
        "Roboto"
    }
}

pub struct Written {
    pub elements: Vec<Element>,
    /// A font of the file is not available, so another one stands in.
    pub changed_font: bool,
}

/// The address a click on the shape or on a part of its text opens.
pub fn link_of(node: &Node, links: &Links) -> Option<String> {
    let id = node.find("hlinkClick")?.attr("r:id")?;
    let link = links.get(id).filter(|link| link.is_outside)?;
    let is_safe = ["https://", "http://", "mailto:", "tel:"]
        .iter()
        .any(|start| link.target.starts_with(start));
    (is_safe && link.target.len() <= 2_000).then(|| link.target.clone())
}

fn read_paragraphs(
    body: &Node,
    styles: &Styles,
    scale: f64,
    look: &Look<'_>,
    fonts: &Fonts,
    changed_font: &mut bool,
) -> Vec<Paragraph> {
    let mut styles = styles.clone();
    styles.add(body.child("lstStyle"), look);
    body.all("p")
        .map(|node| {
            let own = node.child("pPr");
            let level = own.and_then(|own| own.num("lvl")).unwrap_or_default() as usize;
            let level = level.min(LEVELS - 1);
            let mut style = styles.0[level].clone();
            if let Some(own) = own {
                style.paragraph(own, look);
            }
            let mut runs: Vec<Run> = Vec::new();
            for part in &node.children {
                let text = match part.name.as_str() {
                    // A line break inside a paragraph is one more line here.
                    "br" => "\n".to_owned(),
                    "r" | "fld" => part.child("t").map(|text| text.text.clone()).unwrap_or_default(),
                    _ => continue,
                };
                let mut look_of_run = style.clone();
                if let Some(own) = part.child("rPr") {
                    look_of_run.run(own, look);
                }
                let text = if look_of_run.uppercase == Some(true) {
                    text.to_uppercase()
                } else {
                    text
                };
                let wanted = look_of_run.font.clone().unwrap_or_default();
                let font = if fonts.has(&wanted) {
                    wanted
                } else {
                    *changed_font |= !text.trim().is_empty();
                    substitute(&wanted).to_owned()
                };
                runs.push(Run {
                    text: text.replace(['\r', '\u{b}'], "\n"),
                    font: Some(font),
                    size: Some((look_of_run.size.unwrap_or(18.0) * scale * POINT).clamp(1.0, 2_000.0)),
                    weight: Some(if look_of_run.bold == Some(true) { 700 } else { 400 }),
                    italic: Some(look_of_run.italic.unwrap_or_default()),
                    underline: Some(look_of_run.underline.unwrap_or_default()),
                    strike: Some(look_of_run.strike.unwrap_or_default()),
                    color: Some(look_of_run.color.unwrap_or_else(|| "#000000".to_owned())),
                });
            }
            Paragraph { style, level, runs }
        })
        .collect()
}

/// Moves what all runs share to the element, so changing the whole text later is one step.
fn gather(element: &mut Element) {
    let Some(runs) = &mut element.runs else { return };
    macro_rules! share {
        ($($field:ident),*) => {$(
            let weighty = runs
                .iter()
                .max_by_key(|run| run.text.chars().filter(|ch| !ch.is_whitespace()).count())
                .and_then(|run| run.$field.clone());
            for run in runs.iter_mut() {
                if run.$field == weighty {
                    run.$field = None;
                }
            }
            element.$field = weighty;
        )*};
    }
    share!(font, size, weight, italic, underline, strike, color);
    let mut joined: Vec<Run> = Vec::new();
    for run in runs.drain(..) {
        match joined.last_mut() {
            Some(last)
                if (Run {
                    text: String::new(),
                    ..last.clone()
                }) == (Run {
                    text: String::new(),
                    ..run.clone()
                }) =>
            {
                last.text += &run.text;
            }
            _ => joined.push(run),
        }
    }
    *runs = joined;
}

fn measure(element: &mut Element, fonts: &Fonts) {
    let id = std::mem::replace(&mut element.id, "x".to_owned());
    // What cannot be laid out is reported when the whole page is checked.
    let _ = tidy_element(element, fonts);
    element.id = id;
}

/// The texts of a shape, placed in a box of `w` by `h` that starts at the origin. Paragraphs with
/// another alignment or kind of list become texts of their own, as a text has one of each.
pub fn write(
    body: &Node,
    styles: &Styles,
    frame: &Frame,
    (w, h): (f64, f64),
    look: &Look<'_>,
    fonts: &Fonts,
) -> Written {
    let mut changed_font = false;
    let mut paragraphs = read_paragraphs(body, styles, frame.scale, look, fonts, &mut changed_font);
    while paragraphs.last().is_some_and(Paragraph::is_empty) {
        paragraphs.pop();
    }
    let lead: f64 = paragraphs
        .iter()
        .take_while(|paragraph| paragraph.is_empty())
        .map(|paragraph| paragraph.size() * FONT_HEIGHT)
        .sum();
    let first = paragraphs
        .iter()
        .position(|paragraph| !paragraph.is_empty())
        .unwrap_or_default();
    paragraphs.drain(..first);
    if paragraphs.is_empty() {
        return Written {
            elements: Vec::new(),
            changed_font: false,
        };
    }

    let [left, top, right, bottom] = frame.insets;
    let room = ((w - left - right).max(1.0), (h - top - bottom).max(1.0));
    let mut parts: Vec<Vec<Paragraph>> = Vec::new();
    for paragraph in paragraphs {
        let same = parts.last().and_then(|part| part.last()).is_some_and(|last| {
            paragraph.is_empty()
                || (last.style.align.unwrap_or_default() == paragraph.style.align.unwrap_or_default()
                    && last.style.list.flatten() == paragraph.style.list.flatten())
        });
        match parts.last_mut() {
            Some(part) if same => part.push(paragraph),
            _ => parts.push(vec![paragraph]),
        }
    }

    let mut elements = Vec::new();
    let mut y = lead;
    for (index, part) in parts.into_iter().enumerate() {
        let size = part.iter().map(Paragraph::size).fold(0.0, f64::max);
        let list = part[0].style.list.flatten();
        // A list that starts further in is moved as a whole.
        let lowest = part.iter().map(|paragraph| paragraph.level).min().unwrap_or_default();
        let gap = |space: &Option<Space>, size: f64| space.as_ref().map_or(0.0, |space| space.pixels(size));
        let before = if index == 0 {
            0.0
        } else {
            gap(&part[0].style.before, part[0].size())
        };
        let between: f64 = part
            .windows(2)
            .map(|pair| gap(&pair[0].style.after, pair[0].size()) + gap(&pair[1].style.before, pair[1].size()))
            .sum();
        let after = part.last().map_or(0.0, |last| gap(&last.style.after, last.size()));
        let line = match &part[0].style.line {
            Some(Space::Part(line)) => (line - frame.tighter).max(0.5) * FONT_HEIGHT,
            Some(Space::Points(points)) => points * POINT / size,
            None => (1.0 - frame.tighter) * FONT_HEIGHT,
        };
        let spacing = part[0].style.spacing.unwrap_or_default() * POINT / size;
        let align = part[0].style.align.unwrap_or_default();
        let mut runs: Vec<Run> = Vec::new();
        for (index, paragraph) in part.into_iter().enumerate() {
            let tabs = "\t".repeat(if list.is_some() {
                paragraph.level - lowest.min(paragraph.level)
            } else {
                0
            });
            let mut own = paragraph.runs;
            if own.is_empty() {
                own.push(Run {
                    size: Some(paragraph.style.size.unwrap_or(18.0) * frame.scale * POINT),
                    ..runs.last().cloned().unwrap_or_default()
                });
                own[0].text = String::new();
            }
            own[0]
                .text
                .insert_str(0, &format!("{}{tabs}", if index > 0 { "\n" } else { "" }));
            runs.extend(own);
        }
        let indent = if list.is_some() {
            lowest as f64 * size * 1.4
        } else {
            0.0
        };
        let mut element = Element {
            kind: Kind::Text,
            x: indent,
            w: (room.0 - indent).max(1.0),
            runs: Some(runs),
            align: Some(align),
            list,
            line_height: Some(line.clamp(0.5, 5.0)),
            letter_spacing: (spacing.abs() > 0.001).then_some(spacing.clamp(-0.3, 3.0)),
            ..Element::default()
        };
        gather(&mut element);
        if !frame.wraps {
            element.w = 0.0;
        }
        measure(&mut element, fonts);
        if between > 0.0 && element.h > 0.0 {
            // The room between paragraphs is spread over the lines, so the text stays one piece.
            element.line_height = Some((line * (element.h + between) / element.h).clamp(0.5, 5.0));
            measure(&mut element, fonts);
        }
        if !frame.wraps {
            let share = match align {
                Align::Center => 0.5,
                Align::Right => 1.0,
                _ if frame.is_centered => 0.5,
                _ => 0.0,
            };
            element.x = (room.0 - element.w) * share;
        }
        y += before;
        element.y = y;
        y += element.h + after;
        elements.push(element);
    }

    // Another font may be wider than the one the box was made for.
    let shrink = (room.1 / y).max(0.7);
    if changed_font && frame.wraps && shrink < 0.98 {
        y *= shrink;
        for element in &mut elements {
            element.y *= shrink;
            element.size = element.size.map(|size| (size * shrink).max(1.0));
            for run in element.runs.iter_mut().flatten() {
                run.size = run.size.map(|size| (size * shrink).max(1.0));
            }
            measure(element, fonts);
        }
    }
    for element in &mut elements {
        element.x += left;
        element.y += top + (room.1 - y) * frame.anchor;
    }
    Written { elements, changed_font }
}

/// The plain words of a text, a line for every paragraph.
pub fn plain(body: &Node) -> String {
    let lines: Vec<String> = body
        .all("p")
        .map(|paragraph| {
            paragraph
                .children
                .iter()
                .map(|part| match part.name.as_str() {
                    "br" => "\n",
                    "r" | "fld" => part.child("t").map_or("", |text| text.text.as_str()),
                    _ => "",
                })
                .collect()
        })
        .collect();
    lines.join("\n").trim().to_owned()
}
