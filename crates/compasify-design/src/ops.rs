//! Changes to a design. People, the API and assistants all send the same operations, and undo and
//! live updates are operations too.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::fonts::Fonts;
use crate::model::{Document, Element, Page, Unit};
use crate::resize;
use crate::tidy::{tidy_document, tidy_element, tidy_page};

/// A page by its id or by its number, counting from 1.
const MAX_OPS: usize = 5_000;
/// What the pages made from a list may hold together.
const MAX_COPIED_BYTES: usize = 12 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged, expecting = "a page is its number, counting from 1, or its id")]
pub enum PageRef {
    Number(usize),
    Id(String),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    Front,
    Back,
    Forward,
    Backward,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    /// Puts elements on a page, on top or at `index` from the back.
    Add {
        page: PageRef,
        elements: Vec<Element>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
    },
    /// Replaces the given fields of the elements; null clears a field.
    Update {
        ids: Vec<String>,
        set: Map<String, Value>,
    },
    Remove {
        ids: Vec<String>,
    },
    Order {
        ids: Vec<String>,
        to: Layer,
    },
    /// Puts the elements of a page in this order, from back to front.
    Arrange {
        page: PageRef,
        ids: Vec<String>,
    },
    /// Lines elements up with each other, or with the page.
    Align {
        ids: Vec<String>,
        to: Edge,
        #[serde(default)]
        page: bool,
    },
    /// Spreads elements evenly, or with `gap` pixels between them.
    Distribute {
        ids: Vec<String>,
        axis: Axis,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<f64>,
    },
    AddPage {
        page: Box<Page>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
    },
    /// Puts copies of a page after it, one for every row. `{{name}}` in the texts, links and codes of
    /// a copy becomes the value of `name`, and so does the picture of an image named `{{name}}`.
    CopyPage {
        page: PageRef,
        #[serde(default = "one_row", skip_serializing_if = "Vec::is_empty")]
        rows: Vec<BTreeMap<String, String>>,
    },
    UpdatePage {
        page: PageRef,
        set: Map<String, Value>,
    },
    RemovePage {
        page: PageRef,
    },
    ArrangePages {
        ids: Vec<String>,
    },
    UpdateDesign {
        set: Map<String, Value>,
    },
    /// Swaps colors everywhere, or on one page.
    Recolor {
        colors: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<PageRef>,
    },
    /// Changes the paper size and moves and scales everything to fit it.
    Resize {
        width: f64,
        height: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<Unit>,
    },
}

fn one_row() -> Vec<BTreeMap<String, String>> {
    vec![BTreeMap::new()]
}

pub struct Context<'a> {
    pub fonts: &'a Fonts,
    /// Makes the ids of new elements and pages.
    pub new_id: &'a mut dyn FnMut() -> String,
    /// Refuses a change to something that is gone. Without it such changes are skipped, so an edit
    /// that crosses someone else's removal does not take the rest of the edit with it.
    pub strict: bool,
}

/// Applies all operations or none.
pub fn apply(document: &Document, ops: Vec<Op>, context: &mut Context<'_>) -> Result<Document, String> {
    let mut next = document.clone();
    for (index, op) in ops.into_iter().enumerate() {
        apply_one(&mut next, op, context).map_err(|error| format!("Operation {}: {error}", index + 1))?;
    }
    tidy_document(&mut next)?;
    Ok(next)
}

/// Reads operations one by one, so a mistake is reported with its place and reason.
pub fn parse(value: Value) -> Result<Vec<Op>, String> {
    let Value::Array(items) = value else {
        return Err("Send the operations as a list.".to_owned());
    };
    if items.len() > MAX_OPS {
        return Err(format!("Send up to {MAX_OPS} operations at once."));
    }
    items
        .into_iter()
        .enumerate()
        .map(|(index, mut item)| {
            // One element or id may be written without a list around it.
            if let Some(fields) = item.as_object_mut() {
                for (one, many) in [("id", "ids"), ("element", "elements")] {
                    if let Some(value) = fields.remove(one) {
                        fields.insert(many.to_owned(), json!([value]));
                    }
                }
                // Ids are unique in a design, so a page named next to them says nothing new.
                let op = fields.get("op").and_then(Value::as_str);
                if matches!(op, Some("update" | "remove" | "order" | "distribute")) {
                    fields.remove("page");
                }
            }
            // Read apart, so the message names the field and not just the operation.
            if let Some(elements) = item.get("elements").and_then(Value::as_array) {
                for (at, element) in elements.iter().enumerate() {
                    read_element(element.clone())
                        .map_err(|error| format!("Operation {}, element {}: {error}", index + 1, at + 1))?;
                }
            }
            if let Some(elements) = item.pointer("/page/elements").and_then(Value::as_array) {
                for (at, element) in elements.iter().enumerate() {
                    read_element(element.clone())
                        .map_err(|error| format!("Operation {}, element {}: {error}", index + 1, at + 1))?;
                }
            }
            serde_json::from_value(item).map_err(|error| format!("Operation {}: {error}", index + 1))
        })
        .collect()
}

fn read_element(value: Value) -> Result<Element, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

fn page_index(document: &Document, page: &PageRef) -> Result<usize, String> {
    let found = match page {
        PageRef::Number(number) => number.checked_sub(1).filter(|index| *index < document.pages.len()),
        PageRef::Id(id) => document.pages.iter().position(|page| page.id == *id),
    };
    found.ok_or_else(|| match page {
        PageRef::Number(number) => format!("There is no page {number}; the design has {}.", document.pages.len()),
        PageRef::Id(id) => format!("There is no page \"{id}\"."),
    })
}

fn find(document: &Document, id: &str) -> Option<(usize, usize)> {
    document.pages.iter().enumerate().find_map(|(page, content)| {
        let at = content.elements.iter().position(|element| element.id == id)?;
        Some((page, at))
    })
}

fn find_all(document: &Document, ids: &[String], context: &Context<'_>) -> Result<Vec<(usize, usize)>, String> {
    let mut found = Vec::with_capacity(ids.len());
    for id in ids {
        match find(document, id) {
            Some(at) => found.push(at),
            None if context.strict => return Err(format!("There is no element \"{id}\".")),
            None => {}
        }
    }
    Ok(found)
}

fn merge<T: Serialize + for<'de> Deserialize<'de>>(
    target: &T,
    set: &Map<String, Value>,
    read: impl Fn(Value) -> Result<T, String>,
) -> Result<T, String> {
    let mut value = serde_json::to_value(target).map_err(|error| error.to_string())?;
    let fields = value.as_object_mut().ok_or("Nothing to change.")?;
    for (key, new) in set {
        if new.is_null() {
            fields.remove(key);
        } else {
            fields.insert(key.clone(), new.clone());
        }
    }
    read(value)
}

fn fresh_id(taken: &mut HashSet<String>, wanted: &str, new_id: &mut dyn FnMut() -> String) -> String {
    let mut id = wanted.to_owned();
    while id.is_empty() || taken.contains(&id) {
        id = new_id();
    }
    taken.insert(id.clone());
    id
}

fn element_ids(document: &Document) -> HashSet<String> {
    document.elements().map(|element| element.id.clone()).collect()
}

/// Gives new elements ids nobody uses. Groups are renamed along when an id had to change, so a copy
/// does not join the group of the original.
fn prepare(document: &Document, elements: &mut [Element], context: &mut Context<'_>) -> Result<(), String> {
    let mut taken = element_ids(document);
    let used_groups: HashSet<String> = document
        .elements()
        .filter_map(|element| element.group.clone())
        .collect();
    let mut groups: HashMap<String, String> = HashMap::new();
    for element in elements {
        let before = element.id.clone();
        element.id = fresh_id(&mut taken, &before, context.new_id);
        if !before.is_empty()
            && element.id != before
            && let Some(group) = &mut element.group
            && used_groups.contains(group)
        {
            *group = groups
                .entry(group.clone())
                .or_insert_with(|| (context.new_id)())
                .clone();
        }
        tidy_element(element, context.fonts).map_err(|error| describe(element, &error))?;
    }
    Ok(())
}

fn describe(element: &Element, error: &str) -> String {
    format!(
        "Element \"{}\": {error}",
        element.name.as_deref().unwrap_or(&element.id)
    )
}

fn apply_one(document: &mut Document, op: Op, context: &mut Context<'_>) -> Result<(), String> {
    match op {
        Op::Add {
            page,
            mut elements,
            index,
        } => {
            let page = match page_index(document, &page) {
                Ok(page) => page,
                Err(error) if context.strict => return Err(error),
                Err(_) => return Ok(()),
            };
            prepare(document, &mut elements, context)?;
            let target = &mut document.pages[page].elements;
            let at = index.unwrap_or(target.len()).min(target.len());
            target.splice(at..at, elements);
        }
        Op::Update { ids, set } => {
            if set.contains_key("id") {
                return Err("An id cannot change.".to_owned());
            }
            for (page, at) in find_all(document, &ids, context)? {
                let element = &mut document.pages[page].elements[at];
                let mut set = set.clone();
                // Setting plain text replaces the runs, which keep the look of the first one.
                let text = set.remove("text");
                if text == Some(Value::Null) {
                    set.insert("runs".to_owned(), Value::Null);
                }
                if let Some(text) = text.and_then(|text| text.as_str().map(str::to_owned)) {
                    let mut run = element
                        .runs
                        .as_ref()
                        .and_then(|runs| runs.first().cloned())
                        .unwrap_or_default();
                    run.text = text;
                    set.insert("runs".to_owned(), json!([run]));
                }
                // The size of a text follows its content, so it is measured again.
                let mut next = merge(element, &set, read_element).map_err(|error| describe(element, &error))?;
                tidy_element(&mut next, context.fonts).map_err(|error| describe(&next, &error))?;
                *element = next;
            }
        }
        Op::Remove { ids } => {
            find_all(document, &ids, context)?;
            for page in &mut document.pages {
                page.elements.retain(|element| !ids.contains(&element.id));
            }
        }
        Op::Order { ids, to } => {
            find_all(document, &ids, context)?;
            for page in &mut document.pages {
                reorder(&mut page.elements, &ids, to);
            }
        }
        Op::Arrange { page, ids } => {
            let Ok(page) = page_index(document, &page) else {
                return if context.strict {
                    Err("There is no such page.".to_owned())
                } else {
                    Ok(())
                };
            };
            sort_by_ids(&mut document.pages[page].elements, &ids, |element| &element.id);
        }
        Op::Align { ids, to, page } => align(document, &ids, to, page, context)?,
        Op::Distribute { ids, axis, gap } => distribute(document, &ids, axis, gap, context)?,
        Op::AddPage { page, index } => {
            let mut page = *page;
            let mut taken = document.pages.iter().map(|page| page.id.clone()).collect();
            page.id = fresh_id(&mut taken, &page.id, context.new_id);
            prepare(document, &mut page.elements, context)?;
            tidy_page(&mut page)?;
            let at = index.unwrap_or(document.pages.len()).min(document.pages.len());
            document.pages.insert(at, page);
        }
        Op::CopyPage { page, rows } => {
            let index = match page_index(document, &page) {
                Ok(index) => index,
                Err(error) if context.strict => return Err(error),
                Err(_) => return Ok(()),
            };
            if rows.len() + document.pages.len() > crate::model::MAX_PAGES {
                return Err(format!("A design holds up to {} pages.", crate::model::MAX_PAGES));
            }
            let mut room = MAX_COPIED_BYTES;
            for (offset, row) in rows.iter().enumerate() {
                let mut copy = fill_in(&document.pages[index], row, &mut room)?;
                copy.id = (context.new_id)();
                prepare(document, &mut copy.elements, context)?;
                document.pages.insert(index + 1 + offset, copy);
            }
        }
        Op::UpdatePage { page, set } => {
            let page = match page_index(document, &page) {
                Ok(page) => page,
                Err(error) if context.strict => return Err(error),
                Err(_) => return Ok(()),
            };
            if set.contains_key("id") || set.contains_key("elements") {
                return Err("Change elements with their own operations; the id of a page cannot change.".to_owned());
            }
            let target = &mut document.pages[page];
            let elements = std::mem::take(&mut target.elements);
            let changed = merge(target, &set, |value| {
                if let Some(fill) = value.get("background") {
                    read_element(json!({"type": "shape", "fill": fill}))
                        .map_err(|error| error.replace("`fill`", "`background`"))?;
                }
                serde_json::from_value(value).map_err(|error| error.to_string())
            });
            target.elements = elements;
            let mut next: Page = changed?;
            next.elements = std::mem::take(&mut target.elements);
            tidy_page(&mut next)?;
            *target = next;
        }
        Op::RemovePage { page } => match page_index(document, &page) {
            Ok(_) if document.pages.len() == 1 => return Err("A design keeps at least one page.".to_owned()),
            Ok(page) => {
                document.pages.remove(page);
            }
            Err(error) if context.strict => return Err(error),
            Err(_) => {}
        },
        Op::ArrangePages { ids } => sort_by_ids(&mut document.pages, &ids, |page| &page.id),
        Op::UpdateDesign { set } => {
            if set.contains_key("pages") {
                return Err("Change pages with their own operations.".to_owned());
            }
            let pages = std::mem::take(&mut document.pages);
            let changed = merge(document, &set, |value| {
                serde_json::from_value(value).map_err(|error| error.to_string())
            });
            document.pages = pages;
            let mut next = changed?;
            next.pages = std::mem::take(&mut document.pages);
            *document = next;
        }
        Op::Recolor { colors, page } => {
            let only = page.map(|page| page_index(document, &page)).transpose()?;
            recolor(document, &colors, only)?;
        }
        Op::Resize { width, height, unit } => {
            resize::resize(document, width, height, context.fonts)?;
            if let Some(unit) = unit {
                document.unit = unit;
            }
        }
    }
    Ok(())
}

fn fill_in(page: &Page, row: &BTreeMap<String, String>, room: &mut usize) -> Result<Page, String> {
    fn take(room: &mut usize, bytes: usize) -> Result<(), String> {
        *room = room
            .checked_sub(bytes)
            .ok_or("These rows make too much content. Use fewer rows or shorter values.")?;
        Ok(())
    }
    /// Goes through the text once, so a value that holds a placeholder itself is not filled in again.
    fn filled(text: &str, row: &BTreeMap<String, String>, room: &mut usize) -> Result<String, String> {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find("{{") {
            out.push_str(&rest[..at]);
            let inside = &rest[at + 2..];
            let value = inside
                .find("}}")
                .and_then(|end| Some((row.get(inside[..end].trim())?, end)));
            if let Some((value, end)) = value {
                take(room, value.len())?;
                out.push_str(value);
                rest = &inside[end + 2..];
            } else {
                out.push_str("{{");
                rest = inside;
            }
        }
        out.push_str(rest);
        Ok(out)
    }
    fn replace(value: &mut Value, row: &BTreeMap<String, String>, room: &mut usize) -> Result<(), String> {
        match value {
            Value::String(text) if text.contains("{{") => *text = filled(text, row, room)?,
            Value::Array(items) => {
                for item in items {
                    replace(item, row, room)?;
                }
            }
            Value::Object(fields) => {
                for item in fields.values_mut() {
                    replace(item, row, room)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    let mut page = page.clone();
    for element in &mut page.elements {
        let picture = element.name.as_deref().and_then(|name| {
            let name = name.trim().strip_prefix("{{")?.strip_suffix("}}")?;
            row.get(name.trim())
        });
        if element.kind == crate::model::Kind::Image
            && let Some(picture) = picture
        {
            element.src = Some(picture.clone());
            element.ratio = None;
        }
    }
    let mut value = serde_json::to_value(page).map_err(|error| error.to_string())?;
    take(room, value.to_string().len())?;
    replace(&mut value, row, room)?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

/// Unknown ids are left out and unnamed items keep their place at the end.
fn sort_by_ids<T>(items: &mut [T], ids: &[String], id: impl Fn(&T) -> &String) {
    let rank: HashMap<&String, usize> = ids.iter().enumerate().map(|(index, id)| (id, index)).collect();
    items.sort_by_key(|item| rank.get(id(item)).copied().unwrap_or(usize::MAX));
}

fn reorder(elements: &mut [Element], ids: &[String], to: Layer) {
    let moves = |element: &Element| ids.contains(&element.id);
    match to {
        Layer::Front => elements.sort_by_key(|element| moves(element)),
        Layer::Back => elements.sort_by_key(|element| !moves(element)),
        Layer::Forward => {
            for index in (0..elements.len().saturating_sub(1)).rev() {
                if moves(&elements[index]) && !moves(&elements[index + 1]) {
                    elements.swap(index, index + 1);
                }
            }
        }
        Layer::Backward => {
            for index in 1..elements.len() {
                if moves(&elements[index]) && !moves(&elements[index - 1]) {
                    elements.swap(index, index - 1);
                }
            }
        }
    }
}

/// Elements that move as one: a group, or a single element.
struct Block {
    page: usize,
    members: Vec<usize>,
    bounds: [f64; 4],
}

fn units(document: &Document, ids: &[String], context: &Context<'_>) -> Result<Vec<Block>, String> {
    let mut found: Vec<(Option<String>, Block)> = Vec::new();
    for (page, at) in find_all(document, ids, context)? {
        let element = &document.pages[page].elements[at];
        let bounds = element.bounds();
        match found
            .iter_mut()
            .find(|(group, unit)| group.is_some() && *group == element.group && unit.page == page)
        {
            Some((_, unit)) => {
                unit.members.push(at);
                unit.bounds = join(unit.bounds, bounds);
            }
            None => found.push((
                element.group.clone(),
                Block {
                    page,
                    members: vec![at],
                    bounds,
                },
            )),
        }
    }
    Ok(found.into_iter().map(|(_, unit)| unit).collect())
}

pub fn join(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn shift(document: &mut Document, unit: &Block, dx: f64, dy: f64) {
    for at in &unit.members {
        let element = &mut document.pages[unit.page].elements[*at];
        element.x += dx;
        element.y += dy;
    }
}

fn align(
    document: &mut Document,
    ids: &[String],
    to: Edge,
    to_page: bool,
    context: &Context<'_>,
) -> Result<(), String> {
    let units = units(document, ids, context)?;
    let Some(first) = units.first() else { return Ok(()) };
    // One thing on its own can only line up with the page.
    let around = if to_page || units.len() == 1 {
        let (w, h) = document.size_of(&document.pages[first.page]);
        [0.0, 0.0, w, h]
    } else {
        units.iter().map(|unit| unit.bounds).reduce(join).unwrap_or_default()
    };
    for unit in &units {
        let [left, top, right, bottom] = unit.bounds;
        let (dx, dy) = match to {
            Edge::Left => (around[0] - left, 0.0),
            Edge::Center => ((around[0] + around[2] - left - right) / 2.0, 0.0),
            Edge::Right => (around[2] - right, 0.0),
            Edge::Top => (0.0, around[1] - top),
            Edge::Middle => (0.0, (around[1] + around[3] - top - bottom) / 2.0),
            Edge::Bottom => (0.0, around[3] - bottom),
        };
        shift(document, unit, dx, dy);
    }
    Ok(())
}

fn distribute(
    document: &mut Document,
    ids: &[String],
    axis: Axis,
    gap: Option<f64>,
    context: &Context<'_>,
) -> Result<(), String> {
    let side = match axis {
        Axis::Horizontal => 0,
        Axis::Vertical => 1,
    };
    if gap.is_some_and(|gap| !gap.is_finite() || gap.abs() > crate::model::MAX_SIDE) {
        return Err(format!("`gap` must be from -{0} to {0}.", crate::model::MAX_SIDE));
    }
    let mut units = units(document, ids, context)?;
    if units.len() < 2 {
        return Ok(());
    }
    units.sort_by(|a, b| a.bounds[side].total_cmp(&b.bounds[side]));
    let from = units[0].bounds[side];
    let to = units.iter().map(|unit| unit.bounds[side + 2]).fold(f64::MIN, f64::max);
    let sizes: f64 = units.iter().map(|unit| unit.bounds[side + 2] - unit.bounds[side]).sum();
    let gap = gap.unwrap_or((to - from - sizes) / (units.len() - 1) as f64);
    let mut at = from;
    for unit in &units {
        let by = at - unit.bounds[side];
        shift(
            document,
            unit,
            if side == 0 { by } else { 0.0 },
            if side == 1 { by } else { 0.0 },
        );
        at += unit.bounds[side + 2] - unit.bounds[side] + gap;
    }
    Ok(())
}

fn recolor(document: &mut Document, colors: &BTreeMap<String, String>, only: Option<usize>) -> Result<(), String> {
    let colors: HashMap<String, &String> = colors
        .iter()
        .map(|(from, to)| (from.to_ascii_lowercase(), to))
        .collect();
    if let Some(bad) = colors.values().find(|color| !crate::svg::is_color(color)) {
        return Err(format!("\"{bad}\" is not a color."));
    }
    // Every color is stored as a string of its own, so swapping strings reaches all of them.
    fn swap(value: &mut Value, colors: &HashMap<String, &String>) {
        match value {
            Value::String(text) => {
                if let Some(to) = text
                    .starts_with('#')
                    .then(|| colors.get(&text.to_ascii_lowercase()))
                    .flatten()
                {
                    text.clone_from(to);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| swap(item, colors)),
            Value::Object(fields) => fields
                .iter_mut()
                .filter(|(key, _)| !matches!(key.as_str(), "text" | "labels" | "value" | "name" | "notes"))
                .for_each(|(_, item)| swap(item, colors)),
            _ => {}
        }
    }
    for (index, page) in document.pages.iter_mut().enumerate() {
        if only.is_some_and(|only| only != index) {
            continue;
        }
        let mut value = serde_json::to_value(&*page).map_err(|error| error.to_string())?;
        swap(&mut value, &colors);
        *page = serde_json::from_value(value).map_err(|error| error.to_string())?;
        // The colors inside a drawing are swapped when it is drawn.
        for element in &mut page.elements {
            let Some(svg) = &element.svg else { continue };
            let lower = svg.to_ascii_lowercase();
            for (from, to) in &colors {
                if lower.contains(&format!("\"{from}\"")) {
                    let map = element.colors.get_or_insert_default();
                    map.entry(from.clone()).or_insert_with(|| (*to).clone());
                }
            }
        }
    }
    if only.is_none() {
        for color in &mut document.palette {
            if let Some(to) = colors.get(&color.to_ascii_lowercase()) {
                color.clone_from(to);
            }
        }
    }
    Ok(())
}

/// The operations that turn `before` into `after`. The other way around they undo it.
pub fn diff(before: &Document, after: &Document) -> Vec<Op> {
    let mut ops = Vec::new();
    let set = changes(before, after, &["pages"]);
    if !set.is_empty() {
        ops.push(Op::UpdateDesign { set });
    }
    let old_pages: HashMap<&str, &Page> = before.pages.iter().map(|page| (page.id.as_str(), page)).collect();
    let old_ids = element_ids(before);
    let mut added = Vec::new();
    // Added first: a design always keeps a page.
    for (index, page) in after.pages.iter().enumerate() {
        if old_pages.contains_key(page.id.as_str()) {
            continue;
        }
        let mut page = page.clone();
        // Elements that came from another page wait until they have left it.
        if page.elements.iter().any(|element| old_ids.contains(&element.id)) {
            added.push(Op::Add {
                page: PageRef::Id(page.id.clone()),
                elements: std::mem::take(&mut page.elements),
                index: None,
            });
        }
        ops.push(Op::AddPage {
            page: Box::new(page),
            index: Some(index),
        });
    }
    let kept: HashSet<&str> = after.pages.iter().map(|page| page.id.as_str()).collect();
    for page in before.pages.iter().filter(|page| !kept.contains(page.id.as_str())) {
        ops.push(Op::RemovePage {
            page: PageRef::Id(page.id.clone()),
        });
    }

    let mut order: Vec<&str> = before.pages.iter().map(|page| page.id.as_str()).collect();
    for (index, page) in after.pages.iter().enumerate() {
        if !old_pages.contains_key(page.id.as_str()) {
            order.insert(index.min(order.len()), &page.id);
        }
    }
    order.retain(|id| kept.contains(id));
    if !order
        .iter()
        .copied()
        .eq(after.pages.iter().map(|page| page.id.as_str()))
    {
        ops.push(Op::ArrangePages {
            ids: after.pages.iter().map(|page| page.id.clone()).collect(),
        });
    }

    for page in &after.pages {
        let Some(old) = old_pages.get(page.id.as_str()) else {
            continue;
        };
        let reference = PageRef::Id(page.id.clone());
        let set = changes(*old, page, &["elements"]);
        if !set.is_empty() {
            ops.push(Op::UpdatePage {
                page: reference.clone(),
                set,
            });
        }
        let old_elements: HashMap<&str, &Element> = old
            .elements
            .iter()
            .map(|element| (element.id.as_str(), element))
            .collect();
        let now: HashSet<&str> = page.elements.iter().map(|element| element.id.as_str()).collect();
        let gone: Vec<String> = old
            .elements
            .iter()
            .filter(|element| !now.contains(element.id.as_str()))
            .map(|element| element.id.clone())
            .collect();
        if !gone.is_empty() {
            ops.push(Op::Remove { ids: gone });
        }
        let mut order: Vec<&str> = old
            .elements
            .iter()
            .map(|element| element.id.as_str())
            .filter(|id| now.contains(id))
            .collect();
        for (index, element) in page.elements.iter().enumerate() {
            match old_elements.get(element.id.as_str()) {
                None => {
                    order.insert(index.min(order.len()), &element.id);
                    added.push(Op::Add {
                        page: reference.clone(),
                        elements: vec![element.clone()],
                        index: Some(index),
                    });
                }
                Some(old) if *old != element => ops.push(Op::Update {
                    ids: vec![element.id.clone()],
                    set: changes(*old, element, &[]),
                }),
                Some(_) => {}
            }
        }
        if !order
            .iter()
            .copied()
            .eq(page.elements.iter().map(|element| element.id.as_str()))
        {
            added.push(Op::Arrange {
                page: reference,
                ids: page.elements.iter().map(|element| element.id.clone()).collect(),
            });
        }
    }
    ops.extend(added);
    ops
}

fn changes<T: Serialize>(before: &T, after: &T, skip: &[&str]) -> Map<String, Value> {
    let fields = |value: &T| match serde_json::to_value(value) {
        Ok(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    let before = fields(before);
    let after = fields(after);
    let mut set = Map::new();
    for (key, value) in &after {
        if !skip.contains(&key.as_str()) && before.get(key) != Some(value) {
            set.insert(key.clone(), value.clone());
        }
    }
    for key in before.keys() {
        if !skip.contains(&key.as_str()) && !after.contains_key(key) {
            set.insert(key.clone(), Value::Null);
        }
    }
    set
}
