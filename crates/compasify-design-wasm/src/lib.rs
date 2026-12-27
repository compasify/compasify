//! The design engine for the browser editor. Documents and elements go in and out as JSON.

#![forbid(unsafe_code)]

use compasify_design::{Context, Document, Element, Fonts, Options, Page, apply, background, check, diff, parse};
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

fn read<T: DeserializeOwned>(json: &str) -> Result<T, String> {
    serde_json::from_str(json).map_err(|error| error.to_string())
}

fn write(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string(value).map_err(|error| error.to_string())
}

/// `finished` leaves out what only helps while editing, such as the hint in an empty frame.
fn options(prefix: &str, assets: &str, finished: bool) -> Options {
    Options {
        prefix: prefix.to_owned(),
        assets: assets.to_owned(),
        finished,
        transparent: false,
    }
}

#[wasm_bindgen]
#[derive(Default)]
pub struct Designer {
    fonts: Fonts,
}

#[wasm_bindgen]
impl Designer {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_font(&mut self, family: &str, weight: u16, italic: bool, data: Vec<u8>) -> Result<(), String> {
        self.fonts.add(family, weight, italic, data)
    }

    /// Changes to things that are gone are skipped. New ids start with `ids`.
    pub fn apply(&self, document: &str, ops: &str, ids: &str) -> Result<String, String> {
        let document: Document = read(document)?;
        let mut count = 0;
        let mut new_id = || {
            count += 1;
            format!("{ids}{count}")
        };
        let after = apply(
            &document,
            parse(read(ops)?)?,
            &mut Context {
                fonts: &self.fonts,
                new_id: &mut new_id,
                strict: false,
            },
        )?;
        write(&after)
    }

    /// The element as it would be stored, with its text measured.
    pub fn measure(&self, element: &str) -> Result<String, String> {
        let mut element: Element = read(element)?;
        compasify_design::tidy_element(&mut element, &self.fonts)?;
        write(&element)
    }

    pub fn element(&self, element: &str, prefix: &str, assets: &str, finished: bool) -> Result<String, String> {
        Ok(compasify_design::element(
            &read(element)?,
            &self.fonts,
            &options(prefix, assets, finished),
        ))
    }

    pub fn check(&self, document: &str) -> Result<String, String> {
        write(&check(&read(document)?, &self.fonts))
    }

    /// Where the text of a shape starts and how wide it may be: x, y, height.
    pub fn text_box(&self, element: &str) -> Result<Vec<f64>, String> {
        let element: Element = read(element)?;
        Ok(compasify_design::text_of(&element, &self.fonts)
            .map(|(laid, x, y)| vec![x, y, laid.height])
            .unwrap_or_default())
    }

    /// The column widths and row heights of a table.
    pub fn table_grid(&self, element: &str) -> Result<String, String> {
        write(&compasify_design::table_grid(&read(element)?, &self.fonts))
    }
}

#[wasm_bindgen]
pub fn page_background(page: &str, width: f64, height: f64, prefix: &str, assets: &str) -> Result<String, String> {
    let page: Page = read(page)?;
    Ok(background(&page, (width, height), 0.0, &options(prefix, assets, false)))
}

/// The operations that turn one document into another; the other way around they undo it.
#[wasm_bindgen]
pub fn difference(before: &str, after: &str) -> Result<String, String> {
    write(&diff(&read(before)?, &read(after)?))
}

#[wasm_bindgen]
pub fn shape_names() -> Vec<String> {
    compasify_design::shape_names().map(str::to_owned).collect()
}

#[wasm_bindgen]
pub fn shape_outline(name: &str, width: f64, height: f64) -> String {
    compasify_design::shape_outline(name, width, height, 0.0)
}
