//! The parts of an Office file: a zip of XML files that point at each other.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};

/// Far above real files, but low enough that a crafted one cannot fill the memory.
const MAX_TOTAL_BYTES: u64 = 400 * 1024 * 1024;
const MAX_XML_BYTES: usize = 40 * 1024 * 1024;
const MAX_PARTS: usize = 20_000;
const MAX_DEPTH: usize = 200;

/// An XML element. Names are kept without their namespace prefix, except for attributes that have one.
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    attrs: Vec<(String, String)>,
    pub children: Vec<Self>,
    pub text: String,
}

impl Node {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn num(&self, name: &str) -> Option<f64> {
        // Percentages are written both as 50000 and as 50%.
        let value = self.attr(name)?;
        match value.strip_suffix('%') {
            Some(percent) => percent.parse::<f64>().ok().map(|percent| percent * 1000.0),
            None => value.parse().ok(),
        }
        .filter(|value: &f64| value.is_finite())
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        self.attr(name).map(|value| matches!(value, "1" | "true" | "on"))
    }

    pub fn child(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|child| child.name == name)
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.children.iter().filter(move |child| child.name == name)
    }

    pub fn at(&self, path: &[&str]) -> Option<&Self> {
        path.iter().try_fold(self, |node, name| node.child(name))
    }

    /// The first element of this name anywhere below.
    pub fn find(&self, name: &str) -> Option<&Self> {
        self.children.iter().find_map(|child| {
            if child.name == name {
                Some(child)
            } else {
                child.find(name)
            }
        })
    }
}

fn open(start: &BytesStart<'_>) -> Result<Node, String> {
    let mut node = Node {
        name: start.local_name().as_ref().to_owned(),
        ..Node::default()
    };
    for attr in start.attributes() {
        let attr = attr.map_err(|error| error.to_string())?;
        let value = attr
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|error| error.to_string())?;
        node.attrs.push((attr.key.as_ref().to_owned(), value.into_owned()));
    }
    Ok(node)
}

/// Newer content comes with an older version for programs that do not know it. The older one is
/// taken, except for charts, whose older version is only a note that they cannot be shown.
fn settle(node: Node) -> Vec<Node> {
    if node.name != "AlternateContent" {
        return vec![node];
    }
    let mut choice = None;
    let mut fallback = None;
    for child in node.children {
        match child.name.as_str() {
            "Choice" if choice.is_none() => choice = Some(child),
            "Fallback" => fallback = Some(child),
            _ => {}
        }
    }
    let has_chart = choice
        .as_ref()
        .and_then(|choice| choice.find("graphicData"))
        .and_then(|data| data.attr("uri"))
        .is_some_and(|uri| uri.contains("chart"));
    match (choice, fallback) {
        (_, Some(fallback)) if !has_chart && !fallback.children.is_empty() => fallback.children,
        (Some(choice), _) => choice.children,
        (None, fallback) => fallback.map(|fallback| fallback.children).unwrap_or_default(),
    }
}

pub fn parse(bytes: &[u8]) -> Result<Node, String> {
    if bytes.len() > MAX_XML_BYTES {
        return Err("A part of the file is too large.".to_owned());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "A part of the file is not UTF-8.".to_owned())?;
    let mut reader = quick_xml::Reader::from_str(text.trim_start_matches('\u{feff}'));
    let mut stack = vec![Node::default()];
    loop {
        match reader.read_event().map_err(|error| error.to_string())? {
            Event::Start(start) => {
                if stack.len() > MAX_DEPTH {
                    return Err("The file is nested too deeply.".to_owned());
                }
                stack.push(open(&start)?);
            }
            Event::Empty(start) => {
                let node = open(&start)?;
                stack.last_mut().ok_or("The file is broken.")?.children.push(node);
            }
            Event::End(_) => {
                let node = stack.pop().ok_or("The file is broken.")?;
                stack
                    .last_mut()
                    .ok_or("The file is broken.")?
                    .children
                    .extend(settle(node));
            }
            Event::Text(part) => {
                stack.last_mut().ok_or("The file is broken.")?.text += &part;
            }
            Event::CData(part) => {
                stack.last_mut().ok_or("The file is broken.")?.text += &part;
            }
            Event::GeneralRef(name) => {
                let written = format!("&{};", &*name);
                let text = quick_xml::escape::unescape(&written).map_err(|error| error.to_string())?;
                stack.last_mut().ok_or("The file is broken.")?.text += &text;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let root = stack.swap_remove(0);
    root.children
        .into_iter()
        .next()
        .ok_or_else(|| "A part of the file is empty.".to_owned())
}

#[derive(Clone, Debug)]
pub struct Link {
    /// The last word of the address that names the kind, such as `slideLayout`.
    pub kind: String,
    /// The path of a part, or an address outside the file.
    pub target: String,
    pub is_outside: bool,
}

pub type Links = HashMap<String, Link>;

pub struct Package {
    parts: HashMap<String, Vec<u8>>,
}

impl Package {
    pub fn open(bytes: &[u8]) -> Result<Self, String> {
        let broken = |_| "This is not a PowerPoint file, or it is damaged or protected by a password.".to_owned();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(broken)?;
        if archive.len() > MAX_PARTS {
            return Err("The file has too many parts.".to_owned());
        }
        let mut left = MAX_TOTAL_BYTES;
        let mut parts = HashMap::new();
        for index in 0..archive.len() {
            let file = archive.by_index(index).map_err(broken)?;
            if file.is_dir() {
                continue;
            }
            let name = file.name().trim_start_matches('/').to_owned();
            let mut data = Vec::new();
            // Counted while reading, as the size a file claims to have may be wrong.
            file.take(left + 1)
                .read_to_end(&mut data)
                .map_err(|_| "The file is damaged.".to_owned())?;
            left = left
                .checked_sub(data.len() as u64)
                .ok_or("The file is too large when it is unpacked.")?;
            parts.insert(name, data);
        }
        Ok(Self { parts })
    }

    pub fn bytes(&self, part: &str) -> Option<&[u8]> {
        self.parts.get(part).map(Vec::as_slice)
    }

    pub fn xml(&self, part: &str) -> Result<Node, String> {
        parse(self.bytes(part).ok_or_else(|| format!("The part {part} is missing."))?)
    }

    pub fn links(&self, part: &str) -> Links {
        let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
        let path = join(folder, &format!("_rels/{name}.rels"));
        let Ok(root) = self.xml(&path) else {
            return Links::new();
        };
        root.children
            .iter()
            .filter_map(|link| {
                let is_outside = link.attr("TargetMode") == Some("External");
                let target = link.attr("Target")?;
                Some((
                    link.attr("Id")?.to_owned(),
                    Link {
                        kind: link.attr("Type")?.rsplit('/').next()?.to_owned(),
                        target: if is_outside {
                            target.to_owned()
                        } else {
                            join(folder, target)
                        },
                        is_outside,
                    },
                ))
            })
            .collect()
    }
}

pub fn of_kind<'a>(links: &'a Links, kind: &str) -> Option<&'a str> {
    links
        .values()
        .find(|link| link.kind == kind && !link.is_outside)
        .map(|link| link.target.as_str())
}

fn join(folder: &str, target: &str) -> String {
    let mut path: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        folder.split('/').filter(|part| !part.is_empty()).collect()
    };
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            part => path.push(part),
        }
    }
    path.join("/")
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            // Not allowed in XML at all.
            '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\u{fffe}' | '\u{ffff}' => {}
            ch => out.push(ch),
        }
    }
    out
}
