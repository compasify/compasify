//! Colors and fills as Office writes them: a color of the theme with changes on top.

use std::collections::HashMap;

use compasify_design::{Fill, Gradient, GradientKind, Stop, rgba};

use crate::xml::Node;

#[derive(Clone, Debug, Default)]
pub struct Theme {
    pub colors: HashMap<String, String>,
    pub headings: String,
    pub body: String,
    pub fills: Vec<Node>,
    pub backgrounds: Vec<Node>,
    pub lines: Vec<Node>,
}

impl Theme {
    pub fn read(root: &Node) -> Self {
        let mut theme = Self::default();
        let Some(elements) = root.child("themeElements") else {
            return theme;
        };
        for item in elements.child("clrScheme").iter().flat_map(|scheme| &scheme.children) {
            if let Some(color) = item.children.first().and_then(|value| base(value, &Colors::default())) {
                theme.colors.insert(item.name.clone(), color);
            }
        }
        let font = |kind: &str| {
            elements
                .at(&["fontScheme", kind, "latin"])
                .and_then(|font| font.attr("typeface"))
                .unwrap_or_default()
                .to_owned()
        };
        theme.headings = font("majorFont");
        theme.body = font("minorFont");
        let styles = |kind: &str| {
            elements
                .at(&["fmtScheme", kind])
                .map(|list| list.children.clone())
                .unwrap_or_default()
        };
        theme.fills = styles("fillStyleLst");
        theme.backgrounds = styles("bgFillStyleLst");
        theme.lines = styles("lnStyleLst");
        theme
    }

    pub fn accents(&self) -> Vec<String> {
        (1..=6)
            .filter_map(|number| self.colors.get(&format!("accent{number}")).cloned())
            .collect()
    }
}

/// What color names mean on a slide.
#[derive(Clone, Default)]
pub struct Colors<'a> {
    pub theme: Option<&'a Theme>,
    /// From the names slides use to those of the theme, such as `bg1` to `lt1`.
    pub map: HashMap<String, String>,
    /// The color a style of the theme is used with.
    pub placeholder: Option<String>,
}

impl Colors<'_> {
    fn named(&self, name: &str) -> Option<String> {
        if name == "phClr" {
            return self.placeholder.clone();
        }
        let name = self.map.get(name).map_or(name, String::as_str);
        let name = match name {
            "bg1" => "lt1",
            "tx1" => "dk1",
            "bg2" => "lt2",
            "tx2" => "dk2",
            name => name,
        };
        self.theme?.colors.get(name).cloned()
    }
}

fn preset(name: &str) -> Option<&'static str> {
    Some(match name {
        "black" => "#000000",
        "white" => "#ffffff",
        "red" => "#ff0000",
        "green" => "#008000",
        "blue" => "#0000ff",
        "yellow" => "#ffff00",
        "orange" => "#ffa500",
        "purple" => "#800080",
        "gray" | "grey" => "#808080",
        "lightGray" | "ltGray" => "#d3d3d3",
        "darkGray" | "dkGray" => "#a9a9a9",
        "cyan" => "#00ffff",
        "magenta" => "#ff00ff",
        "navy" => "#000080",
        "teal" => "#008080",
        "lime" => "#00ff00",
        "maroon" => "#800000",
        "olive" => "#808000",
        "silver" => "#c0c0c0",
        "pink" => "#ffc0cb",
        "brown" => "#a52a2a",
        "gold" => "#ffd700",
        _ => return None,
    })
}

fn base(node: &Node, colors: &Colors<'_>) -> Option<String> {
    let value = node.attr("val");
    let hex = |value: &str| {
        let color = format!("#{}", value.to_ascii_lowercase());
        compasify_design::is_color(&color).then_some(color)
    };
    match node.name.as_str() {
        "srgbClr" => hex(value?),
        "sysClr" => node
            .attr("lastClr")
            .and_then(hex)
            .or_else(|| Some(if value? == "window" { "#ffffff" } else { "#000000" }.to_owned())),
        "schemeClr" => colors.named(value?),
        "prstClr" => preset(value?).map(str::to_owned),
        "scrgbClr" => {
            let part = |name: &str| Some(from_linear(node.num(name)? / 100_000.0));
            Some(hex_of([part("r")?, part("g")?, part("b")?], 1.0))
        }
        "hslClr" => {
            let hue = node.num("hue")? / 60_000.0 / 360.0;
            Some(hex_of(
                from_hsl([hue, node.num("sat")? / 100_000.0, node.num("lum")? / 100_000.0]),
                1.0,
            ))
        }
        _ => None,
    }
}

fn hex_of(rgb: [f64; 3], alpha: f64) -> String {
    let byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let [r, g, b] = rgb.map(byte);
    if alpha < 0.999 {
        format!("#{r:02x}{g:02x}{b:02x}{:02x}", byte(alpha))
    } else {
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

fn to_linear(value: f64) -> f64 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

fn to_hsl([r, g, b]: [f64; 3]) -> [f64; 3] {
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let light = f64::midpoint(high, low);
    let span = high - low;
    if span < 1e-9 {
        return [0.0, 0.0, light];
    }
    let saturation = span / (1.0 - (2.0 * light - 1.0).abs()).max(1e-9);
    let sector = if high == r {
        ((g - b) / span).rem_euclid(6.0)
    } else if high == g {
        (b - r) / span + 2.0
    } else {
        (r - g) / span + 4.0
    };
    [sector / 6.0, saturation, light]
}

fn from_hsl([hue, saturation, light]: [f64; 3]) -> [f64; 3] {
    let (saturation, light) = (saturation.clamp(0.0, 1.0), light.clamp(0.0, 1.0));
    let chroma = (1.0 - (2.0 * light - 1.0).abs()) * saturation;
    let sector = hue.rem_euclid(1.0) * 6.0;
    let middle = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let rgb = match sector as u8 {
        0 => [chroma, middle, 0.0],
        1 => [middle, chroma, 0.0],
        2 => [0.0, chroma, middle],
        3 => [0.0, middle, chroma],
        4 => [middle, 0.0, chroma],
        _ => [chroma, 0.0, middle],
    };
    rgb.map(|value| value + light - chroma / 2.0)
}

/// The color written inside `parent`, such as a `solidFill`.
pub fn color_in(parent: &Node, colors: &Colors<'_>) -> Option<String> {
    let node = parent.children.iter().find(|child| child.name.ends_with("Clr"))?;
    let color = base(node, colors)?;
    let [r, g, b, mut alpha] = rgba(&color)?;
    let mut rgb = [r, g, b];
    for change in &node.children {
        let Some(amount) = change.num("val").map(|value| value / 100_000.0) else {
            continue;
        };
        let hsl = |rgb: [f64; 3], change: &dyn Fn(&mut [f64; 3])| {
            let mut hsl = to_hsl(rgb);
            change(&mut hsl);
            from_hsl(hsl)
        };
        rgb = match change.name.as_str() {
            "alpha" => {
                alpha = amount;
                rgb
            }
            "lumMod" => hsl(rgb, &|hsl| hsl[2] *= amount),
            "lumOff" => hsl(rgb, &|hsl| hsl[2] += amount),
            "satMod" => hsl(rgb, &|hsl| hsl[1] *= amount),
            "satOff" => hsl(rgb, &|hsl| hsl[1] += amount),
            "hueOff" => hsl(rgb, &|hsl| hsl[0] += amount * 100_000.0 / 60_000.0 / 360.0),
            "shade" => rgb.map(|value| from_linear(to_linear(value) * amount)),
            "tint" => rgb.map(|value| from_linear(to_linear(value) * amount + 1.0 - amount)),
            _ => rgb,
        };
    }
    Some(hex_of(rgb, alpha))
}

fn gradient(node: &Node, colors: &Colors<'_>) -> Option<Fill> {
    let mut stops: Vec<Stop> = node
        .child("gsLst")?
        .all("gs")
        .filter_map(|stop| {
            Some(Stop {
                color: color_in(stop, colors)?,
                at: (stop.num("pos")? / 100_000.0).clamp(0.0, 1.0),
            })
        })
        .collect();
    stops.sort_by(|a, b| a.at.total_cmp(&b.at));
    stops.truncate(12);
    if stops.len() < 2 {
        return stops.pop().map(|stop| Fill::Color(stop.color));
    }
    if node.child("path").is_some() {
        return Some(Fill::Gradient(Gradient {
            gradient: GradientKind::Radial,
            angle: 0.0,
            stops,
        }));
    }
    let angle = node.child("lin").and_then(|line| line.num("ang")).unwrap_or_default() / 60_000.0;
    Some(Fill::Gradient(Gradient {
        gradient: GradientKind::Linear,
        angle: angle.rem_euclid(360.0),
        stops,
    }))
}

pub enum Paint {
    None,
    Fill(Fill),
    /// The id of the link to the picture.
    Picture(String, Option<f64>),
    /// The fill of the group around it.
    Group,
}

/// The fill among the children of `parent`. Nothing when none is written, so a style may decide.
pub fn paint_in(parent: &Node, colors: &Colors<'_>) -> Option<Paint> {
    parent.children.iter().find_map(|node| paint(node, colors))
}

pub fn paint(node: &Node, colors: &Colors<'_>) -> Option<Paint> {
    let fill = |fill: Option<Fill>| Some(fill.map_or(Paint::None, Paint::Fill));
    match node.name.as_str() {
        "noFill" => Some(Paint::None),
        "solidFill" => fill(color_in(node, colors).map(Fill::Color)),
        "gradFill" => fill(gradient(node, colors)),
        "pattFill" => fill(
            node.child("fgClr")
                .and_then(|node| color_in(node, colors))
                .map(Fill::Color),
        ),
        "grpFill" => Some(Paint::Group),
        "blipFill" => {
            let blip = node.child("blip")?;
            let opacity = blip
                .child("alphaModFix")
                .and_then(|node| node.num("amt"))
                .map(|amount| (amount / 100_000.0).clamp(0.0, 1.0));
            Some(Paint::Picture(blip.attr("r:embed")?.to_owned(), opacity))
        }
        _ => None,
    }
}
