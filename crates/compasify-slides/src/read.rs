//! Reads a PowerPoint file into a document of the design engine.

use std::collections::{BTreeSet, HashMap};

use compasify_design::{
    Align, Cap, Cell, Crop, Dash, Document, Element, Fill, Fonts, ImageFill, Kind, MAX_ELEMENTS_PER_PAGE, MAX_PAGES,
    Page, Route, Shadow, Stroke, Unit, VAlign,
};
use serde::Serialize;

use crate::color::{Colors, Paint, Theme, color_in, paint, paint_in};
use crate::text::{self, Frame, Look, Styles};
use crate::xml::{Links, Node, Package, of_kind};
use crate::{EMU, chart, path};

/// What a file had that a presentation here cannot hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Loss {
    Animations,
    Media,
    Charts,
    Objects,
    Pictures,
    Fonts,
    Shapes,
    Slides,
}

pub struct Picture {
    pub name: String,
    pub bytes: Vec<u8>,
}

pub struct Deck {
    /// Its pictures are named `asset:1`, `asset:2` and so on, after their place in `pictures`.
    pub document: Document,
    pub pictures: Vec<Picture>,
    pub lost: BTreeSet<Loss>,
}

pub fn read(bytes: &[u8], fonts: &Fonts) -> Result<Deck, String> {
    let package = Package::open(bytes)?;
    let start = package.links("");
    let main = of_kind(&start, "officeDocument").ok_or("This is not a PowerPoint file.")?;
    let root = package.xml(main)?;
    if root.name != "presentation" {
        return Err("This is not a PowerPoint file.".to_owned());
    }
    let side = |name: &str, fallback: f64| {
        root.child("sldSz")
            .and_then(|size| size.num(name))
            .map_or(fallback, |side| (side / EMU).round())
            .clamp(16.0, 20_000.0)
    };
    let mut reader = Reader {
        package: &package,
        fonts,
        defaults: root.child("defaultTextStyle"),
        size: (side("cx", 1280.0), side("cy", 720.0)),
        pictures: Vec::new(),
        known: HashMap::new(),
        lost: BTreeSet::new(),
        groups: 0,
    };
    let links = package.links(main);
    let mut pages = Vec::new();
    for slide in root.child("sldIdLst").iter().flat_map(|list| list.all("sldId")) {
        if pages.len() == MAX_PAGES {
            reader.lost.insert(Loss::Slides);
            break;
        }
        let Some(link) = slide.attr("r:id").and_then(|id| links.get(id)) else {
            continue;
        };
        pages.push(reader.slide(&link.target)?);
    }
    if pages.is_empty() {
        return Err("This file has no slides.".to_owned());
    }
    Ok(Deck {
        document: Document {
            width: reader.size.0,
            height: reader.size.1,
            unit: Unit::Px,
            pages,
            ..Document::default()
        },
        pictures: reader.pictures,
        lost: reader.lost,
    })
}

struct Reader<'a> {
    package: &'a Package,
    fonts: &'a Fonts,
    defaults: Option<&'a Node>,
    size: (f64, f64),
    pictures: Vec<Picture>,
    /// Pictures by the part they come from, so one used on every slide is kept once.
    known: HashMap<String, Option<usize>>,
    lost: BTreeSet<Loss>,
    groups: usize,
}

/// Everything the shapes of one part take their look from.
struct Scene<'a> {
    colors: Colors<'a>,
    links: Links,
    /// The layout and the master, for places and styles a slide leaves out.
    above: Vec<&'a Node>,
    master: Option<&'a Node>,
    /// Shapes of a layout or a master, whose placeholders are only hints.
    is_backdrop: bool,
}

#[derive(Clone, Copy, Debug)]
struct Place {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    turn: f64,
    flip_x: bool,
    flip_y: bool,
}

impl Place {
    fn read(node: &Node) -> Option<Self> {
        let (from, size) = (node.child("off")?, node.child("ext")?);
        Some(Self {
            x: from.num("x")? / EMU,
            y: from.num("y")? / EMU,
            w: (size.num("cx")? / EMU).max(0.0),
            h: (size.num("cy")? / EMU).max(0.0),
            turn: node.num("rot").unwrap_or_default() / 60_000.0,
            flip_x: node.flag("flipH").unwrap_or_default(),
            flip_y: node.flag("flipV").unwrap_or_default(),
        })
    }

    fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// A group moves, scales, turns and mirrors what is in it.
#[derive(Clone, Debug)]
struct Group {
    place: Place,
    /// The box its children are counted in: left, top, width and height.
    inner: [f64; 4],
    fill: Option<Fill>,
}

fn apply(groups: &[Group], mut place: Place) -> Place {
    for group in groups.iter().rev() {
        let [left, top, width, height] = group.inner;
        let (sx, sy) = (
            if width > 0.0 { group.place.w / width } else { 1.0 },
            if height > 0.0 { group.place.h / height } else { 1.0 },
        );
        let (cx, cy) = place.center();
        let (gx, gy) = group.place.center();
        let mut dx = (cx - left) * sx + group.place.x - gx;
        let mut dy = (cy - top) * sy + group.place.y - gy;
        // On its side, the width of a shape follows the height of the group.
        let is_sideways = (place.turn.rem_euclid(180.0) - 90.0).abs() < 45.0;
        let (sw, sh) = if is_sideways { (sy, sx) } else { (sx, sy) };
        (place.w, place.h) = (place.w * sw, place.h * sh);
        if group.place.flip_x {
            dx = -dx;
            place.flip_x = !place.flip_x;
            place.turn = -place.turn;
        }
        if group.place.flip_y {
            dy = -dy;
            place.flip_y = !place.flip_y;
            place.turn = -place.turn;
        }
        let (sin, cos) = group.place.turn.to_radians().sin_cos();
        let (cx, cy) = (gx + dx * cos - dy * sin, gy + dx * sin + dy * cos);
        place.turn += group.place.turn;
        (place.x, place.y) = (cx - place.w / 2.0, cy - place.h / 2.0);
    }
    place.turn = place.turn.rem_euclid(360.0);
    place
}

struct Placeholder<'a> {
    kind: &'a str,
    index: Option<&'a str>,
}

fn placeholder(shape: &Node) -> Option<Placeholder<'_>> {
    let holder = shape
        .children
        .iter()
        .find(|child| child.name.starts_with("nv"))?
        .at(&["nvPr", "ph"])?;
    Some(Placeholder {
        kind: holder.attr("type").unwrap_or("obj"),
        index: holder.attr("idx"),
    })
}

fn is_title(kind: &str) -> bool {
    matches!(kind, "title" | "ctrTitle")
}

/// The same placeholder on a layout or a master.
fn counterpart<'a>(part: &'a Node, of: &Placeholder<'_>, is_master: bool) -> Option<&'a Node> {
    let shapes = part.at(&["cSld", "spTree"])?;
    let holders = || {
        shapes
            .children
            .iter()
            .filter_map(|shape| Some((shape, placeholder(shape)?)))
    };
    let same_kind = |a: &str, b: &str| {
        // A master only has a title and a body for all kinds of content.
        let kind = |kind: &str| match kind {
            "ctrTitle" => "title",
            "subTitle" | "obj" | "tbl" | "chart" | "dgm" | "media" | "clipArt" | "pic" if is_master => "body",
            _ => "",
        };
        a == b || (!kind(a).is_empty() && kind(a) == b) || (is_title(a) && is_title(b))
    };
    let by_index = holders()
        .find(|(_, holder)| !is_master && of.index.is_some() && holder.index == of.index)
        .map(|(shape, _)| shape);
    by_index.or_else(|| {
        holders()
            .find(|(_, holder)| same_kind(of.kind, holder.kind))
            .map(|(shape, _)| shape)
    })
}

/// Names of outlines here for those of Office.
fn outline(preset: &str) -> Option<&'static str> {
    Some(match preset {
        "rect"
        | "flowChartProcess"
        | "roundRect"
        | "flowChartAlternateProcess"
        | "snipRoundRect"
        | "round1Rect"
        | "round2SameRect"
        | "round2DiagRect"
        | "bevel"
        | "frame"
        | "foldedCorner"
        | "flowChartPredefinedProcess"
        | "flowChartInternalStorage"
        | "wedgeRectCallout"
        | "plaque"
        | "can"
        | "cube"
        | "flowChartMagneticDisk"
        | "actionButtonBlank"
        | "flowChartDocument"
        | "flowChartMultidocument" => "rect",
        "flowChartTerminator" => "pill",
        "ellipse" | "flowChartConnector" => "ellipse",
        "donut" => "ring",
        "triangle" | "flowChartExtract" => "triangle",
        "flowChartMerge" => "triangle_down",
        "rtTriangle" => "right_triangle",
        "diamond" | "flowChartDecision" => "diamond",
        "parallelogram" | "flowChartInputOutput" => "parallelogram",
        "trapezoid" | "flowChartManualOperation" => "trapezoid",
        "pentagon" => "pentagon",
        "hexagon" | "flowChartPreparation" => "hexagon",
        "octagon" => "octagon",
        "plus" | "mathPlus" => "cross",
        "star5" => "star",
        "star4" => "star4",
        "star6" => "star6",
        "star8" | "star7" => "star8",
        "star10" | "star12" | "star16" | "irregularSeal1" | "irregularSeal2" => "burst",
        "star24" | "star32" => "badge",
        "rightArrow" | "stripedRightArrow" | "notchedRightArrow" => "arrow_right",
        "leftArrow" => "arrow_left",
        "upArrow" => "arrow_up",
        "downArrow" => "arrow_down",
        "leftRightArrow" => "arrow_both",
        "chevron" => "chevron",
        "homePlate" => "tag",
        "ribbon" | "ribbon2" => "ribbon",
        "lightningBolt" => "lightning",
        "heart" => "heart",
        "teardrop" => "drop",
        "cloud" | "cloudCallout" => "cloud",
        "wedgeRoundRectCallout" => "speech",
        "wedgeEllipseCallout" => "speech_round",
        "moon" => "crescent",
        "wave" | "doubleWave" => "flag",
        "gear6" | "gear9" => "gear",
        "plaqueTabs" | "octagonTabs" | "snip2DiagRect" => "notched",
        "corner" | "halfFrame" => "corner",
        _ => return None,
    })
}

fn cap(node: Option<&Node>) -> Option<Cap> {
    match node?.attr("type")? {
        "triangle" | "stealth" => Some(Cap::Triangle),
        "arrow" => Some(Cap::Arrow),
        "oval" => Some(Cap::Circle),
        "diamond" => Some(Cap::Diamond),
        _ => None,
    }
}

/// Changes a point of the upright box into its place after the box was turned.
fn turned(element: &mut Element, around: &Place, turn: f64) {
    let (cx, cy) = around.center();
    let (ex, ey) = element.center();
    let (sin, cos) = turn.to_radians().sin_cos();
    let (dx, dy) = (ex - cx, ey - cy);
    element.x = cx + dx * cos - dy * sin - element.w / 2.0;
    element.y = cy + dx * sin + dy * cos - element.h / 2.0;
    element.rotation = (element.rotation + turn).rem_euclid(360.0);
}

impl<'a> Reader<'a> {
    fn slide(&mut self, part: &str) -> Result<Page, String> {
        let slide = self.package.xml(part)?;
        let links = self.package.links(part);
        let load = |links: &Links, kind: &str| -> (Option<Node>, String) {
            let path = of_kind(links, kind).unwrap_or_default().to_owned();
            (self.package.xml(&path).ok(), path)
        };
        let (layout, layout_path) = load(&links, "slideLayout");
        let layout_links = self.package.links(&layout_path);
        let (master, master_path) = load(&layout_links, "slideMaster");
        let master_links = self.package.links(&master_path);
        let theme = load(&master_links, "theme")
            .0
            .map(|root| Theme::read(&root))
            .unwrap_or_default();

        let map_of = |node: &Node| -> HashMap<String, String> {
            let names = [
                "bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink",
                "folHlink",
            ];
            names
                .iter()
                .filter_map(|name| Some(((*name).to_owned(), node.attr(name)?.to_owned())))
                .collect()
        };
        let base = master
            .as_ref()
            .and_then(|master| master.child("clrMap"))
            .map(map_of)
            .unwrap_or_default();
        let own = |part: Option<&Node>| {
            part.and_then(|part| part.at(&["clrMapOvr", "overrideClrMapping"]))
                .map(map_of)
        };
        let layout_map = own(layout.as_ref()).unwrap_or_else(|| base.clone());
        let slide_map = own(Some(&slide)).unwrap_or_else(|| layout_map.clone());
        let colors = |map: HashMap<String, String>| Colors {
            theme: Some(&theme),
            map,
            placeholder: None,
        };
        let master = master.as_ref();
        let layout = layout.as_ref();
        let scene = Scene {
            colors: colors(slide_map),
            links,
            above: layout.into_iter().chain(master).collect(),
            master,
            is_backdrop: false,
        };
        let layout_scene = Scene {
            colors: colors(layout_map),
            links: layout_links,
            above: master.into_iter().collect(),
            master,
            is_backdrop: true,
        };
        let master_scene = Scene {
            colors: colors(base),
            links: master_links,
            above: Vec::new(),
            master,
            is_backdrop: true,
        };

        let mut page = Page {
            name: slide
                .child("cSld")
                .and_then(|content| content.attr("name"))
                .map(|name| name.chars().take(200).collect())
                .unwrap_or_default(),
            ..Page::default()
        };
        for (node, scene) in [(Some(&slide), &scene), (layout, &layout_scene), (master, &master_scene)] {
            if let Some(node) = node
                && let Some(fill) = self.background(node, scene)
            {
                page.background = Some(fill);
                break;
            }
        }

        let shows = |node: Option<&Node>| node.is_some_and(|node| node.flag("showMasterSp") != Some(false));
        let mut elements = Vec::new();
        if shows(Some(&slide)) {
            if shows(layout)
                && let Some(tree) = master.and_then(|master| master.at(&["cSld", "spTree"]))
            {
                self.shapes(tree, &master_scene, &[], &mut elements);
            }
            if let Some(tree) = layout.and_then(|layout| layout.at(&["cSld", "spTree"])) {
                self.shapes(tree, &layout_scene, &[], &mut elements);
            }
            // The backdrop is not what people mean to grab when they click.
            for element in &mut elements {
                element.locked = true;
            }
        }
        if let Some(tree) = slide.at(&["cSld", "spTree"]) {
            self.shapes(tree, &scene, &[], &mut elements);
        }
        if elements.len() > MAX_ELEMENTS_PER_PAGE {
            elements.truncate(MAX_ELEMENTS_PER_PAGE);
            self.lost.insert(Loss::Shapes);
        }
        page.elements = elements;
        if slide.child("transition").is_some()
            || slide
                .child("timing")
                .is_some_and(|timing| timing.find("bldLst").is_some() || timing.find("animEffect").is_some())
        {
            self.lost.insert(Loss::Animations);
        }
        page.notes = self.notes(&scene.links);
        Ok(page)
    }

    fn notes(&self, links: &Links) -> String {
        let Some(root) = of_kind(links, "notesSlide").and_then(|path| self.package.xml(path).ok()) else {
            return String::new();
        };
        root.at(&["cSld", "spTree"])
            .iter()
            .flat_map(|tree| tree.all("sp"))
            .filter(|shape| placeholder(shape).is_some_and(|holder| holder.kind == "body"))
            .filter_map(|shape| shape.child("txBody"))
            .map(text::plain)
            .collect::<Vec<_>>()
            .join("\n")
            .chars()
            .take(50_000)
            .collect()
    }

    fn background(&mut self, part: &Node, scene: &Scene<'_>) -> Option<Fill> {
        let node = part.at(&["cSld", "bg"])?;
        if let Some(own) = node.child("bgPr") {
            let paint = paint_in(own, &scene.colors)?;
            return self.fill(paint, &scene.links, &[]);
        }
        let reference = node.child("bgRef")?;
        let index = reference.num("idx")? as usize;
        let colors = Colors {
            placeholder: color_in(reference, &scene.colors),
            ..scene.colors.clone()
        };
        let theme = scene.colors.theme?;
        let style = match index {
            1001.. => theme.backgrounds.get(index - 1001),
            1.. => theme.fills.get(index - 1),
            0 => None,
        };
        let paint = paint(style?, &colors)?;
        self.fill(paint, &scene.links, &[])
            .or(colors.placeholder.map(Fill::Color))
    }

    fn fill(&mut self, paint: Paint, links: &Links, groups: &[Group]) -> Option<Fill> {
        match paint {
            Paint::None => None,
            Paint::Fill(fill) => Some(fill),
            Paint::Group => groups.last().and_then(|group| group.fill.clone()),
            Paint::Picture(id, opacity) => {
                let number = self.picture(&links.get(&id)?.target.clone())?;
                Some(Fill::Image(ImageFill {
                    image: format!("asset:{number}"),
                    opacity,
                }))
            }
        }
    }

    /// The number of the picture in a part, or nothing when it is of a kind that cannot be shown.
    fn picture(&mut self, part: &str) -> Option<usize> {
        if let Some(known) = self.known.get(part) {
            return *known;
        }
        let bytes = self.package.bytes(part);
        let can_show = |bytes: &[u8]| {
            let is_known = matches!(
                bytes,
                [0x89, b'P', b'N', b'G', ..]
                    | [0xff, 0xd8, ..]
                    | [b'G', b'I', b'F', b'8', ..]
                    | [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..]
            );
            is_known && compasify_design::image_size(bytes).is_some() && compasify_design::export::can_open(bytes)
        };
        let number = bytes.filter(|bytes| can_show(bytes)).map(|bytes| {
            self.pictures.push(Picture {
                name: part.rsplit('/').next().unwrap_or(part).to_owned(),
                bytes: bytes.to_vec(),
            });
            self.pictures.len()
        });
        if number.is_none() {
            self.lost.insert(Loss::Pictures);
        }
        self.known.insert(part.to_owned(), number);
        number
    }

    fn shapes(&mut self, tree: &Node, scene: &Scene<'_>, groups: &[Group], out: &mut Vec<Element>) {
        for node in &tree.children {
            let is_hidden = node
                .children
                .iter()
                .find(|child| child.name.starts_with("nv"))
                .and_then(|child| child.child("cNvPr"))
                .and_then(|child| child.flag("hidden"))
                == Some(true);
            if is_hidden || (scene.is_backdrop && placeholder(node).is_some()) {
                continue;
            }
            let from = out.len();
            match node.name.as_str() {
                "sp" => self.shape(node, scene, groups, out),
                "cxnSp" => self.connector(node, scene, groups, out),
                "pic" => self.image(node, scene, groups, out),
                "graphicFrame" => self.frame(node, scene, groups, out),
                "grpSp" => {
                    if let Some(group) = self.group(node, scene, groups) {
                        let mut inner = groups.to_vec();
                        inner.push(group);
                        self.shapes(node, scene, &inner, out);
                    }
                }
                _ => continue,
            }
            // What was one thing in the file moves as one; the outermost group wins.
            if groups.is_empty() && out.len() > from + 1 {
                self.groups += 1;
                for element in &mut out[from..] {
                    element.group = Some(format!("g{}", self.groups));
                }
            }
        }
    }

    fn group(&mut self, node: &Node, scene: &Scene<'_>, groups: &[Group]) -> Option<Group> {
        let look = node.child("grpSpPr")?;
        let fill = paint_in(look, &scene.colors).and_then(|paint| self.fill(paint, &scene.links, groups));
        let Some(frame) = look.child("xfrm") else {
            // Without a place of its own the group changes nothing.
            let (w, h) = self.size;
            let place = Place {
                x: 0.0,
                y: 0.0,
                w,
                h,
                turn: 0.0,
                flip_x: false,
                flip_y: false,
            };
            return Some(Group {
                place,
                inner: [0.0, 0.0, w, h],
                fill,
            });
        };
        let place = Place::read(frame)?;
        let inner = (|| {
            let (from, size) = (frame.child("chOff")?, frame.child("chExt")?);
            Some([
                from.num("x")? / EMU,
                from.num("y")? / EMU,
                size.num("cx")? / EMU,
                size.num("cy")? / EMU,
            ])
        })();
        Some(Group {
            inner: inner.unwrap_or([place.x, place.y, place.w, place.h]),
            place,
            fill,
        })
    }

    /// The line around or along a shape, from the shape itself and then from its style.
    fn stroke(node: &Node, scene: &Scene<'_>) -> Option<(Stroke, Option<Cap>, Option<Cap>)> {
        let own = node.at(&["spPr", "ln"]);
        let reference = node.at(&["style", "lnRef"]);
        let colors = Colors {
            placeholder: reference.and_then(|reference| color_in(reference, &scene.colors)),
            ..scene.colors.clone()
        };
        let styled = reference
            .and_then(|reference| reference.num("idx"))
            .filter(|index| *index >= 1.0)
            .and_then(|index| scene.colors.theme?.lines.get(index as usize - 1));
        let color = |line: &Node| match paint_in(line, &colors)? {
            Paint::Fill(Fill::Color(color)) => Some(Some(color)),
            Paint::Fill(Fill::Gradient(gradient)) => Some(Some(gradient.stops.first()?.color.clone())),
            _ => Some(None),
        };
        let color = own
            .and_then(color)
            .unwrap_or_else(|| styled.and_then(|style| color(style).flatten()))?;
        let width = own
            .and_then(|line| line.num("w"))
            .or_else(|| styled.and_then(|line| line.num("w")))
            .map_or(1.0, |width| width / EMU)
            .clamp(0.25, 500.0);
        let dash = own
            .or(styled)
            .and_then(|line| line.at(&["prstDash"]))
            .and_then(|dash| dash.attr("val"))
            .and_then(|dash| match dash {
                "solid" => None,
                "dot" | "sysDot" => Some(Dash::Dotted),
                _ => Some(Dash::Dashed),
            });
        let end = |name: &str| cap(own.and_then(|line| line.child(name)));
        Some((Stroke { color, width, dash }, end("headEnd"), end("tailEnd")))
    }

    fn shadow(node: &Node, scene: &Scene<'_>) -> Option<Shadow> {
        let shadow = node.at(&["spPr", "effectLst", "outerShdw"])?;
        let away = shadow.num("dist").unwrap_or_default() / EMU;
        let (sin, cos) = (shadow.num("dir").unwrap_or_default() / 60_000.0)
            .to_radians()
            .sin_cos();
        Some(Shadow {
            x: away * cos,
            y: away * sin,
            blur: (shadow.num("blurRad").unwrap_or_default() / EMU).clamp(0.0, 500.0),
            color: color_in(shadow, &scene.colors)?,
        })
    }

    fn radius(geometry: &Node, place: &Place) -> Option<f64> {
        let preset = geometry.attr("prst")?;
        if !matches!(
            preset,
            "roundRect" | "round2SameRect" | "round2DiagRect" | "round1Rect" | "flowChartAlternateProcess"
        ) {
            return None;
        }
        let part = geometry
            .at(&["avLst", "gd"])
            .and_then(|guide| guide.attr("fmla"))
            .and_then(|formula| formula.strip_prefix("val "))
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(16_667.0);
        Some((part / 100_000.0).clamp(0.0, 0.5) * place.w.min(place.h))
    }

    fn shape(&mut self, node: &Node, scene: &Scene<'_>, groups: &[Group], out: &mut Vec<Element>) {
        let empty = Node::default();
        let own = node.child("spPr").unwrap_or(&empty);
        let holder = placeholder(node);
        let body = node.child("txBody");
        // A placeholder nobody filled only shows its hint while editing.
        if holder.is_some()
            && body.is_none_or(|body| text::plain(body).is_empty())
            && paint_in(own, &scene.colors).is_none()
        {
            return;
        }
        let models: Vec<&Node> = holder
            .iter()
            .flat_map(|holder| {
                scene.above.iter().filter_map(move |part| {
                    let is_master = scene.master.is_some_and(|master| std::ptr::eq(master, *part));
                    counterpart(part, holder, is_master)
                })
            })
            .collect();
        let place = std::iter::once(node)
            .chain(models.iter().copied())
            .find_map(|shape| Place::read(shape.at(&["spPr", "xfrm"])?));
        let Some(place) = place.map(|place| apply(groups, place)) else {
            return;
        };
        let geometry = own
            .child("prstGeom")
            .or_else(|| models.iter().find_map(|model| model.at(&["spPr", "prstGeom"])));
        if geometry.and_then(|geometry| geometry.attr("prst")) == Some("line") {
            return self.connector(node, scene, groups, out);
        }

        let mut fill = std::iter::once(node)
            .chain(models.iter().copied())
            .find_map(|shape| paint_in(shape.child("spPr")?, &scene.colors))
            .map(|paint| self.fill(paint, &scene.links, groups));
        if fill.is_none()
            && let Some(reference) = node.at(&["style", "fillRef"])
            && let Some(theme) = scene.colors.theme
        {
            let colors = Colors {
                placeholder: color_in(reference, &scene.colors),
                ..scene.colors.clone()
            };
            let index = reference.num("idx").unwrap_or_default() as usize;
            fill = index
                .checked_sub(1)
                .and_then(|index| theme.fills.get(index))
                .and_then(|style| paint(style, &colors))
                .map(|paint| self.fill(paint, &scene.links, groups));
        }
        let fill = fill.flatten();
        let stroke = std::iter::once(node)
            .chain(models.iter().copied())
            .find(|shape| shape.at(&["spPr", "ln"]).is_some())
            .or(Some(node))
            .and_then(|shape| Self::stroke(shape, scene))
            .map(|(stroke, ..)| stroke);
        let link = text::link_of(node, &scene.links);
        let written = body.map(|body| self.write_text(node, body, holder.as_ref(), &models, &place, scene));

        if fill.is_some() || stroke.is_some() {
            let mut element = Element {
                kind: Kind::Shape,
                x: place.x,
                y: place.y,
                w: place.w.max(1.0),
                h: place.h.max(1.0),
                rotation: place.turn,
                flip_x: place.flip_x,
                flip_y: place.flip_y,
                shadow: Self::shadow(node, scene),
                link: link.clone(),
                fill,
                stroke,
                ..Element::default()
            };
            let drawn = own
                .child("custGeom")
                .and_then(|custom| path::from_geometry(custom, (place.w * EMU, place.h * EMU)));
            if let Some((d, view)) = drawn {
                element.kind = Kind::Path;
                element.d = Some(d);
                element.view = Some(view);
            } else {
                let preset = geometry.and_then(|geometry| geometry.attr("prst")).unwrap_or("rect");
                let name = outline(preset).unwrap_or_else(|| {
                    self.lost.insert(Loss::Shapes);
                    "rect"
                });
                element.shape = Some(name.to_owned());
                element.radius = geometry.and_then(|geometry| Self::radius(geometry, &place));
            }
            // One plain text stays inside its shape, so both are edited as one.
            let is_plain = element.kind == Kind::Shape && !place.flip_x && !place.flip_y;
            if let Some((texts, frame)) = written {
                if is_plain && frame.turn == 0.0 && texts.len() == 1 {
                    let [text] = <[Element; 1]>::try_from(texts).expect("counted above");
                    element.padding = Some(frame.insets[0].min(frame.insets[2]).max(0.0));
                    element.valign = Some(match frame.anchor {
                        anchor if anchor < 0.25 => VAlign::Top,
                        anchor if anchor > 0.75 => VAlign::Bottom,
                        _ => VAlign::Middle,
                    });
                    element = Element {
                        runs: text.runs,
                        font: text.font,
                        size: text.size,
                        weight: text.weight,
                        italic: text.italic,
                        underline: text.underline,
                        strike: text.strike,
                        color: text.color,
                        align: text.align,
                        list: text.list,
                        line_height: text.line_height,
                        letter_spacing: text.letter_spacing,
                        ..element
                    };
                    out.push(element);
                    return;
                }
                out.push(element);
                out.extend(texts);
                return;
            }
            out.push(element);
        } else if let Some((mut texts, _)) = written {
            for text in &mut texts {
                text.link.clone_from(&link);
                text.shadow = None;
            }
            out.extend(texts);
        }
    }

    fn write_text(
        &mut self,
        node: &Node,
        body: &Node,
        holder: Option<&Placeholder<'_>>,
        models: &[&Node],
        place: &Place,
        scene: &Scene<'_>,
    ) -> (Vec<Element>, Frame) {
        let look = Look { colors: &scene.colors };
        let mut styles = Styles::new();
        styles.add(self.defaults, &look);
        let texts = scene.master.and_then(|master| master.child("txStyles"));
        let kind = match holder.map(|holder| holder.kind) {
            Some(kind) if is_title(kind) => "titleStyle",
            Some("body" | "subTitle" | "obj" | "tbl" | "chart" | "pic" | "dgm" | "media") => "bodyStyle",
            _ => "otherStyle",
        };
        styles.add(texts.and_then(|texts| texts.child(kind)), &look);
        for model in models.iter().rev() {
            styles.add(model.at(&["txBody", "lstStyle"]), &look);
        }
        if let Some(reference) = node.at(&["style", "fontRef"]) {
            if let Some(color) = color_in(reference, &scene.colors) {
                styles.set_color(&color);
            }
            let theme = scene.colors.theme;
            match reference.attr("idx") {
                Some("major") => styles.set_font(theme.map(|theme| theme.headings.clone()).unwrap_or_default()),
                Some("minor") => styles.set_font(theme.map(|theme| theme.body.clone()).unwrap_or_default()),
                _ => {}
            }
        }
        let frames: Vec<&Node> = models
            .iter()
            .rev()
            .copied()
            .chain([node])
            .filter_map(|shape| shape.at(&["txBody", "bodyPr"]))
            .collect();
        let frame = Frame::read(&frames);
        let is_sideways = frame.turn != 0.0;
        let room = if is_sideways {
            (place.h, place.w)
        } else {
            (place.w, place.h)
        };
        let written = text::write(body, &styles, &frame, room, &look, self.fonts);
        if written.changed_font {
            self.lost.insert(Loss::Fonts);
        }
        let mut elements = written.elements;
        let (cx, cy) = place.center();
        for element in &mut elements {
            element.x += cx - room.0 / 2.0;
            element.y += cy - room.1 / 2.0;
            turned(element, place, place.turn + frame.turn);
        }
        (elements, frame)
    }

    fn connector(&mut self, node: &Node, scene: &Scene<'_>, groups: &[Group], out: &mut Vec<Element>) {
        let Some(place) = node.at(&["spPr", "xfrm"]).and_then(Place::read) else {
            return;
        };
        let place = apply(groups, place);
        let Some((stroke, start, end)) = Self::stroke(node, scene) else {
            return;
        };
        let preset = node
            .at(&["spPr", "prstGeom"])
            .and_then(|geometry| geometry.attr("prst"))
            .unwrap_or("line");
        let route = if preset.starts_with("bent") {
            Route::Elbow
        } else if preset.starts_with("curved") {
            Route::Curve
        } else {
            Route::Straight
        };
        let mut element = Element {
            kind: Kind::Line,
            stroke: Some(stroke),
            start,
            end,
            shadow: Self::shadow(node, scene),
            ..Element::default()
        };
        if route == Route::Straight {
            let mut from = [place.x, place.y];
            let mut to = [place.x + place.w, place.y + place.h];
            if place.flip_x {
                (from[0], to[0]) = (to[0], from[0]);
            }
            if place.flip_y {
                (from[1], to[1]) = (to[1], from[1]);
            }
            let (cx, cy) = place.center();
            let (sin, cos) = place.turn.to_radians().sin_cos();
            let turn = |[x, y]: [f64; 2]| {
                let (dx, dy) = (x - cx, y - cy);
                [cx + dx * cos - dy * sin, cy + dx * sin + dy * cos]
            };
            element.from = Some(turn(from));
            element.to = Some(turn(to));
        } else {
            element.route = Some(route);
            (element.x, element.y) = (place.x, place.y);
            (element.w, element.h) = (place.w.max(1.0), place.h.max(1.0));
            element.rotation = place.turn;
            (element.flip_x, element.flip_y) = (place.flip_x, place.flip_y);
        }
        out.push(element);
    }

    fn image(&mut self, node: &Node, scene: &Scene<'_>, groups: &[Group], out: &mut Vec<Element>) {
        let models: Vec<&Node> = placeholder(node)
            .iter()
            .flat_map(|holder| scene.above.iter().filter_map(|part| counterpart(part, holder, false)))
            .collect();
        let place = std::iter::once(node)
            .chain(models)
            .find_map(|shape| Place::read(shape.at(&["spPr", "xfrm"])?));
        let Some(place) = place.map(|place| apply(groups, place)) else {
            return;
        };
        if node.find("videoFile").is_some() || node.find("audioFile").is_some() || node.find("media").is_some() {
            self.lost.insert(Loss::Media);
        }
        let mut element = Element {
            kind: Kind::Image,
            x: place.x,
            y: place.y,
            w: place.w.max(1.0),
            h: place.h.max(1.0),
            rotation: place.turn,
            flip_x: place.flip_x,
            flip_y: place.flip_y,
            shadow: Self::shadow(node, scene),
            stroke: Self::stroke(node, scene).map(|(stroke, ..)| stroke),
            link: text::link_of(node, &scene.links),
            name: node
                .at(&["nvPicPr", "cNvPr"])
                .and_then(|name| name.attr("descr"))
                .filter(|name| !name.trim().is_empty())
                .map(|name| name.chars().take(200).collect()),
            ..Element::default()
        };
        if let Some(geometry) = node.at(&["spPr", "prstGeom"]) {
            element.radius = Self::radius(geometry, &place);
            element.shape = geometry
                .attr("prst")
                .and_then(outline)
                .filter(|name| *name != "rect")
                .map(str::to_owned);
        }
        let Some(source) = node.child("blipFill") else { return };
        let number = source
            .child("blip")
            .and_then(|blip| blip.attr("r:embed"))
            .and_then(|id| scene.links.get(id))
            .map(|link| link.target.clone())
            .and_then(|part| self.picture(&part));
        // An empty frame keeps the place of a picture that cannot be shown.
        if let Some(number) = number {
            element.src = Some(format!("asset:{number}"));
            if let Some(Paint::Picture(_, opacity)) = paint(source, &scene.colors) {
                element.opacity = opacity;
            }
            let (w, h) = compasify_design::image_size(&self.pictures[number - 1].bytes).unwrap_or((1.0, 1.0));
            let ratio = (w / h.max(1.0)).clamp(0.001, 1_000.0);
            element.ratio = Some(ratio);
            element.crop = crop(source.child("srcRect"), ratio, place.w / place.h.max(1.0));
        }
        out.push(element);
    }

    fn frame(&mut self, node: &Node, scene: &Scene<'_>, groups: &[Group], out: &mut Vec<Element>) {
        let Some(data) = node.at(&["graphic", "graphicData"]) else {
            return;
        };
        let place = node
            .child("xfrm")
            .and_then(Place::read)
            .map(|place| apply(groups, place));
        let Some(place) = place else { return };
        if let Some(table) = data.child("tbl") {
            out.extend(self.table(table, &place, scene));
        } else if let Some(id) = data.child("chart").and_then(|chart| chart.attr("r:id")) {
            let part = scene.links.get(id).map(|link| link.target.clone()).unwrap_or_default();
            let found = self
                .package
                .xml(&part)
                .ok()
                .and_then(|root| chart::read(&root, &scene.colors));
            match found {
                Some(found) => {
                    if !found.is_whole {
                        self.lost.insert(Loss::Charts);
                    }
                    let (x, y, w, h) = (place.x, place.y, place.w.max(1.0), place.h.max(1.0));
                    let head = if found.title.is_empty() {
                        0.0
                    } else {
                        (h * 0.12).min(40.0)
                    };
                    if head > 0.0 {
                        out.push(Element {
                            kind: Kind::Text,
                            x,
                            y,
                            w,
                            text: Some(found.title),
                            size: Some((head * 0.5).max(10.0)),
                            align: Some(Align::Center),
                            font: Some("Roboto".to_owned()),
                            color: found.element.color.clone(),
                            ..Element::default()
                        });
                    }
                    out.push(Element {
                        x,
                        y: y + head,
                        w,
                        h: h - head,
                        ..found.element
                    });
                }
                None => {
                    self.lost.insert(Loss::Charts);
                }
            }
        } else if let Some(ids) = data.child("relIds") {
            self.diagram(ids, &place, scene, out);
        } else {
            self.lost.insert(Loss::Objects);
            // An embedded file comes with a picture of itself.
            if let Some(picture) = data.find("pic") {
                self.image(picture, scene, groups, out);
            }
        }
    }

    /// SmartArt is kept with a drawing of its shapes, which are read like those of a slide.
    fn diagram(&mut self, ids: &Node, place: &Place, scene: &Scene<'_>, out: &mut Vec<Element>) {
        let drawing = ids
            .attr("r:dm")
            .and_then(|id| scene.links.get(id))
            .and_then(|link| self.package.xml(&link.target).ok())
            .and_then(|root| Some(root.find("dataModelExt")?.attr("relId")?.to_owned()))
            .and_then(|id| scene.links.get(&id))
            .map(|link| link.target.clone());
        let root = drawing.as_ref().and_then(|part| self.package.xml(part).ok());
        let Some((part, root)) = drawing.zip(root) else {
            self.lost.insert(Loss::Objects);
            return;
        };
        let Some(tree) = root.child("spTree") else { return };
        let inner = Scene {
            colors: scene.colors.clone(),
            links: self.package.links(&part),
            above: Vec::new(),
            master: scene.master,
            is_backdrop: false,
        };
        let group = Group {
            place: *place,
            inner: [0.0, 0.0, place.w, place.h],
            fill: None,
        };
        self.shapes(tree, &inner, &[group], out);
    }

    fn table(&mut self, table: &Node, place: &Place, scene: &Scene<'_>) -> Option<Element> {
        let columns: Vec<f64> = table
            .child("tblGrid")?
            .all("gridCol")
            .map(|column| (column.num("w").unwrap_or(1.0) / EMU).max(1.0))
            .collect();
        let looks = table.child("tblPr");
        let has = |name: &str| looks.and_then(|looks| looks.flag(name)) == Some(true);
        let is_styled = looks.is_some_and(|looks| looks.child("tableStyleId").is_some());
        let theme = scene.colors.theme;
        let accent = theme.and_then(|theme| theme.colors.get("accent1").cloned());
        let look = Look { colors: &scene.colors };
        let mut styles = Styles::new();
        styles.add(self.defaults, &look);
        let frame = Frame::read(&[]);
        let mut element = Element {
            kind: Kind::Table,
            x: place.x,
            y: place.y,
            w: place.w.max(1.0),
            h: place.h,
            rotation: place.turn,
            columns: Some(columns.clone()),
            ..Element::default()
        };
        let mut rows = Vec::new();
        let mut heights = 0.0;
        for (row_index, row) in table.all("tr").enumerate() {
            heights += row.num("h").unwrap_or_default() / EMU;
            let mut cells = Vec::new();
            for (column, cell) in row.all("tc").enumerate() {
                let is_covered = cell.flag("hMerge") == Some(true) || cell.flag("vMerge") == Some(true);
                let mut kept = Cell::default();
                if let Some(body) = cell.child("txBody").filter(|_| !is_covered) {
                    kept.text = text::plain(body);
                    let mut styles = styles.clone();
                    if has("firstRow") && row_index == 0 && is_styled {
                        styles.set_color("#ffffff");
                        styles.set_bold();
                    }
                    let width = columns.get(column).copied().unwrap_or(100.0);
                    let written = text::write(body, &styles, &frame, (width, 1000.0), &look, self.fonts);
                    if written.changed_font {
                        self.lost.insert(Loss::Fonts);
                    }
                    if let Some(first) = written.elements.first() {
                        kept.color.clone_from(&first.color);
                        kept.weight = first.weight.filter(|weight| *weight != 400);
                        kept.align = first.align;
                        // A table has one font and size; those of the first text stand for all.
                        element.font = element.font.take().or_else(|| first.font.clone());
                        element.size = element.size.or(first.size);
                    }
                }
                if let Some(looks) = cell.child("tcPr")
                    && let Some(Paint::Fill(fill)) = paint_in(looks, &scene.colors)
                {
                    kept.fill = match fill {
                        Fill::Color(color) => Some(color),
                        Fill::Gradient(gradient) => gradient.stops.first().map(|stop| stop.color.clone()),
                        Fill::Image(_) => None,
                    };
                }
                cells.push(kept);
            }
            rows.push(cells);
        }
        if rows.is_empty() || rows.iter().all(Vec::is_empty) {
            return None;
        }
        element.h = element.h.max(heights);
        element.line_height = Some(1.2);
        if is_styled {
            if has("firstRow") {
                element.header = Some(true);
                element.header_fill.clone_from(&accent);
                element.header_color = Some("#ffffff".to_owned());
            }
            if has("bandRow") {
                element.stripe = accent.as_deref().map(pale);
            }
            element.stroke = Some(Stroke {
                color: "#ffffff".to_owned(),
                width: 1.0,
                dash: None,
            });
        } else {
            let line =
                table
                    .find("lnB")
                    .or_else(|| table.find("lnL"))
                    .and_then(|line| match paint_in(line, &scene.colors)? {
                        Paint::Fill(Fill::Color(color)) => Some(Stroke {
                            color,
                            width: (line.num("w").unwrap_or(EMU) / EMU).clamp(0.25, 20.0),
                            dash: None,
                        }),
                        _ => None,
                    });
            element.stroke = line;
        }
        element.rows = Some(rows);
        Some(element)
    }
}

/// A light version of a color for every other row, as the usual table style has.
fn pale(color: &str) -> String {
    let [r, g, b, _] = compasify_design::rgba(color).unwrap_or([0.5, 0.5, 0.5, 1.0]);
    let part = |value: f64| ((value * 0.2 + 0.8) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", part(r), part(g), part(b))
}

/// The part of a picture that shows, for a box with the sides `shape` to one.
fn crop(cut: Option<&Node>, ratio: f64, shape: f64) -> Option<Crop> {
    let cut = cut?;
    let side = |name: &str| (cut.num(name).unwrap_or_default() / 100_000.0).clamp(0.0, 0.99);
    let (left, top) = (side("l"), side("t"));
    let (seen_w, seen_h) = ((1.0 - left - side("r")).max(0.01), (1.0 - top - side("b")).max(0.01));
    if seen_w > 0.999 && seen_h > 0.999 {
        return None;
    }
    // What a box of this shape shows without zooming in.
    let (full_w, full_h) = if ratio > shape {
        (shape / ratio, 1.0)
    } else {
        (1.0, ratio / shape)
    };
    let zoom = f64::max(full_w / seen_w, full_h / seen_h).clamp(1.0, 20.0);
    let place = |from: f64, seen: f64| {
        let hidden = 1.0 - seen;
        if hidden > 0.001 {
            (from / hidden).clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    Some(Crop {
        x: place(left, full_w / zoom),
        y: place(top, full_h / zoom),
        zoom,
    })
}
