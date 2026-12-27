//! What a design is made of. Unknown fields are refused, so a typo in an operation is reported
//! instead of silently doing nothing.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const MAX_PAGES: usize = 200;
pub const MAX_ELEMENTS_PER_PAGE: usize = 2000;
pub const MAX_SIDE: f64 = 20_000.0;

/// Sizes and positions are in pixels at 96 per inch, so A4 is 794 × 1123.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub width: f64,
    pub height: f64,
    /// The unit people read sizes in; positions stay in pixels.
    #[serde(default)]
    pub unit: Unit,
    /// How far the background runs past the edge for printing.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bleed: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<String>,
    pub pages: Vec<Page>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            width: 794.0,
            height: 1123.0,
            unit: Unit::Mm,
            bleed: 0.0,
            palette: Vec::new(),
            pages: vec![Page {
                id: "p1".to_owned(),
                ..Page::default()
            }],
        }
    }
}

impl Document {
    pub fn size_of(&self, page: &Page) -> (f64, f64) {
        (page.width.unwrap_or(self.width), page.height.unwrap_or(self.height))
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.pages.iter().flat_map(|page| &page.elements)
    }

    /// The fonts a design needs before it can be laid out.
    pub fn fonts(&self) -> Vec<String> {
        let mut found: Vec<String> = self
            .elements()
            .flat_map(|element| {
                element
                    .font
                    .iter()
                    .chain(element.runs.iter().flatten().filter_map(|run| run.font.as_ref()))
            })
            .cloned()
            .collect();
        found.push(DEFAULT_FONT.to_owned());
        found.sort();
        found.dedup();
        found
    }

    /// What the design says, a line for every text, for search and Ask AI.
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        for page in &self.pages {
            if !page.name.is_empty() {
                lines.push(page.name.clone());
            }
            lines.extend(page.elements.iter().map(Element::plain_text).filter(|t| !t.is_empty()));
            if !page.notes.is_empty() {
                lines.push(page.notes.clone());
            }
        }
        lines.join("\n")
    }
}

pub const DEFAULT_FONT: &str = "Inter";

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    #[default]
    Px,
    Mm,
    Cm,
    In,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Page {
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Fill>,
    #[serde(default)]
    pub elements: Vec<Element>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Text,
    Shape,
    Line,
    Path,
    Image,
    Svg,
    Table,
    Chart,
    Qr,
}

macro_rules! element {
    ($($(#[$meta:meta])* $name:ident: $kind:ty,)*) => {
        /// One thing on a page. All kinds share this struct; which fields matter depends on `kind`.
        #[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
        #[serde(deny_unknown_fields)]
        pub struct Element {
            #[serde(default)]
            pub id: String,
            #[serde(rename = "type")]
            pub kind: Kind,
            #[serde(default)]
            pub x: f64,
            #[serde(default)]
            pub y: f64,
            /// Zero is replaced with a size that fits the content.
            #[serde(default)]
            pub w: f64,
            #[serde(default)]
            pub h: f64,
            /// Degrees clockwise around the centre.
            #[serde(default, skip_serializing_if = "is_zero")]
            pub rotation: f64,
            #[serde(default, skip_serializing_if = "is_false")]
            pub flip_x: bool,
            #[serde(default, skip_serializing_if = "is_false")]
            pub flip_y: bool,
            #[serde(default, skip_serializing_if = "is_false")]
            pub locked: bool,
            #[serde(default, skip_serializing_if = "is_false")]
            pub hidden: bool,
            $($(#[$meta])* #[serde(default, skip_serializing_if = "Option::is_none")] pub $name: Option<$kind>,)*
        }
    };
}

element! {
    name: String,
    /// Elements with the same group move together.
    group: String,
    link: String,
    /// 0 to 1.
    opacity: f64,
    blend: Blend,
    shadow: Shadow,
    fill: Fill,
    stroke: Stroke,
    radius: f64,

    /// Text of a `text`, or inside a `shape`. `text` is shorthand that is stored as one run.
    text: String,
    runs: Vec<Run>,
    font: String,
    size: f64,
    weight: u16,
    italic: bool,
    underline: bool,
    strike: bool,
    uppercase: bool,
    color: String,
    align: Align,
    valign: VAlign,
    /// Multiple of the font size.
    line_height: f64,
    /// Fraction of the font size.
    letter_spacing: f64,
    list: List,
    padding: f64,
    effect: TextEffect,
    /// -100 to 100; bends one line of text up or down.
    curve: f64,

    /// Outline of a `shape`, or the frame an `image` is cut to.
    shape: String,

    /// Input shorthand for a straight line, stored as a box with a rotation.
    from: [f64; 2],
    to: [f64; 2],
    route: Route,
    start: Cap,
    end: Cap,

    /// Drawing: SVG path data within a `view` of width and height.
    d: String,
    view: [f64; 2],

    /// `asset:ID` of a file of the page. Without one an image is an empty frame.
    src: String,
    /// Width divided by height of the source file.
    ratio: f64,
    crop: Crop,
    fit: Fit,
    filter: Filter,

    svg: String,
    /// Replaces colors of an `svg`: from the original to the new one.
    colors: BTreeMap<String, String>,

    rows: Vec<Vec<Cell>>,
    /// Relative widths of table columns.
    columns: Vec<f64>,
    header: bool,
    header_fill: String,
    header_color: String,
    stripe: String,

    chart: ChartKind,
    labels: Vec<String>,
    series: Vec<Series>,
    /// Colors of the slices or series, in order.
    palette: Vec<String>,
    legend: bool,
    values: bool,

    /// What a QR code opens or says.
    value: String,
}

impl Element {
    /// The runs of the text, whichever way it was written.
    pub fn text_runs(&self) -> Vec<Run> {
        match (&self.runs, &self.text) {
            (Some(runs), _) => runs.clone(),
            (None, Some(text)) => vec![Run {
                text: text.clone(),
                ..Run::default()
            }],
            _ => Vec::new(),
        }
    }

    pub fn has_text(&self) -> bool {
        self.runs.iter().flatten().any(|run| !run.text.trim().is_empty())
    }

    pub fn plain_text(&self) -> String {
        let mut text: String = self.runs.iter().flatten().map(|run| run.text.as_str()).collect();
        if let Some(rows) = &self.rows {
            let lines: Vec<String> = rows
                .iter()
                .map(|row| row.iter().map(|cell| cell.text.as_str()).collect::<Vec<_>>().join(" "))
                .collect();
            text = lines.join("\n");
        }
        if let Some(labels) = &self.labels {
            text = labels.join(" ");
        }
        text.trim().to_owned()
    }

    pub fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The upright box around the element as it is drawn: left, top, right, bottom.
    pub fn bounds(&self) -> [f64; 4] {
        let (cx, cy) = self.center();
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        let half_w = (self.w * cos).abs() / 2.0 + (self.h * sin).abs() / 2.0;
        let half_h = (self.w * sin).abs() / 2.0 + (self.h * cos).abs() / 2.0;
        [cx - half_w, cy - half_h, cx + half_w, cy + half_h]
    }
}

/// A color, a gradient or a picture.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(
    untagged,
    expecting = "a fill must be a color such as \"#1d4ed8\", {\"gradient\":\"linear\",\"angle\":90,\"stops\":[{\"color\":\"#1d4ed8\",\"at\":0},{\"color\":\"#0f172a\",\"at\":1}]} or {\"image\":\"asset:ID\"}"
)]
pub enum Fill {
    Color(String),
    Gradient(Gradient),
    Image(ImageFill),
}

impl Fill {
    pub fn color(&self) -> Option<&str> {
        match self {
            Self::Color(color) => Some(color),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Gradient {
    pub gradient: GradientKind,
    /// Degrees; 0 runs from left to right and 90 from top to bottom.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: f64,
    pub stops: Vec<Stop>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GradientKind {
    Linear,
    Radial,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    pub color: String,
    /// 0 to 1.
    pub at: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ImageFill {
    pub image: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    pub color: String,
    pub width: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<Dash>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Dash {
    Solid,
    Dashed,
    Dotted,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Shadow {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub blur: f64,
    pub color: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Blend {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    SoftLight,
    HardLight,
    Difference,
    Luminosity,
    Color,
}

/// Text with one look. Fields that are left out follow the element.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strike: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum List {
    Bullet,
    Number,
    Check,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EffectKind {
    Shadow,
    Lift,
    Hollow,
    Splice,
    Outline,
    Echo,
    Glitch,
    Neon,
    Background,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TextEffect {
    #[serde(rename = "type")]
    pub kind: EffectKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// 0 to 100: how strong, thick, far or round the effect is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    /// Degrees; where the shadow, echo or splice goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    #[default]
    Straight,
    Elbow,
    Curve,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Cap {
    #[default]
    None,
    Arrow,
    Triangle,
    Circle,
    Square,
    Diamond,
    Bar,
}

/// Which part of a photo shows when it fills its box.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Crop {
    /// 0 keeps the left edge in view, 1 the right edge.
    #[serde(default = "half")]
    pub x: f64,
    #[serde(default = "half")]
    pub y: f64,
    /// 1 just fills the box; 2 shows the photo twice as large.
    #[serde(default = "one")]
    pub zoom: f64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
}

/// Photo adjustments. Every number runs from -100 to 100, or from 0 where only one direction makes sense.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Filter {
    #[serde(skip_serializing_if = "is_zero")]
    pub brightness: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub contrast: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub saturation: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub warmth: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub tint: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub fade: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub blur: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub vignette: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub sepia: f64,
    /// The color of the shadows and of the highlights.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duotone: Option<[String; 2]>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Cell {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
}

/// A cell can be written as plain text.
impl<'de> Deserialize<'de> for Cell {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Full {
            #[serde(default)]
            text: String,
            fill: Option<String>,
            color: Option<String>,
            weight: Option<u16>,
            align: Option<Align>,
        }
        #[derive(Deserialize)]
        #[serde(
            untagged,
            expecting = "a table cell must be a text or {\"text\":\"…\",\"weight\":700,\"color\":\"#111827\",\"fill\":\"#f3f4f6\"}"
        )]
        enum Written {
            Text(String),
            Number(serde_json::Number),
            Full(Full),
        }
        Ok(match Written::deserialize(deserializer)? {
            Written::Text(text) => Self {
                text,
                ..Self::default()
            },
            Written::Number(number) => Self {
                text: number.to_string(),
                ..Self::default()
            },
            Written::Full(full) => Self {
                text: full.text,
                fill: full.fill,
                color: full.color,
                weight: full.weight,
                align: full.align,
            },
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    #[default]
    Column,
    Bar,
    StackedColumn,
    StackedBar,
    Line,
    Area,
    Pie,
    Donut,
    Radar,
    ProgressBar,
    ProgressRing,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Series {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub values: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

fn is_false(value: &bool) -> bool {
    !value
}

fn half() -> f64 {
    0.5
}

fn one() -> f64 {
    1.0
}
