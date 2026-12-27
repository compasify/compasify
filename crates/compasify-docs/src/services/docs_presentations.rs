//! Bringing PowerPoint files into presentation pages.

use std::collections::BTreeSet;

use compasify_design::{Context, Document, Element, Fonts, Op, Page as Sheet, apply};
use compasify_slides::Loss;

use crate::models::{Page, User};
use crate::services::docs_designs::{self, Edited};

/// The pictures are stored last, so a file that cannot be read leaves nothing behind.
pub async fn import(page: &Page, actor: &User, file: Vec<u8>) -> laravel::Result<(Edited, BTreeSet<Loss>)> {
    let fonts = docs_designs::fonts(page.organization_id).await?;
    let (mut document, pictures, lost) = docs_designs::draw(move || {
        let deck = compasify_slides::read(&file, &fonts)?;
        let mut lost = deck.lost;
        let mut sheets = deck.document.pages;
        for sheet in &mut sheets {
            if drop_pictures(sheet, &|source| {
                picture_at(source).is_some_and(|at| {
                    deck.pictures
                        .get(at)
                        .is_none_or(|picture| !docs_designs::is_picture(&picture.bytes))
                })
            }) {
                lost.insert(Loss::Pictures);
            }
        }
        let document = built(
            docs_designs::slides(deck.document.width, deck.document.height),
            sheets,
            &fonts,
            &mut lost,
        )?;
        Ok((document, deck.pictures, lost))
    })
    .await?;

    let mut stored = vec![None; pictures.len()];
    for sheet in &mut document.pages {
        for source in docs_designs::images_of(sheet) {
            let Some(at) = picture_at(source) else { continue };
            let id = match stored[at] {
                Some(id) => id,
                None => {
                    let picture = &pictures[at];
                    let asset = docs_designs::add_image(page, actor, &picture.name, &picture.bytes).await?;
                    stored[at] = Some(asset.id);
                    asset.id
                }
            };
            *source = format!("asset:{id}");
        }
    }
    Ok((docs_designs::replace(page, actor, document).await?, lost))
}

/// The reader names pictures by their place in its list, from 1.
fn picture_at(source: &str) -> Option<usize> {
    source.strip_prefix("asset:")?.parse::<usize>().ok()?.checked_sub(1)
}

/// Takes out the pictures that are not wanted, and says whether there were any.
fn drop_pictures(sheet: &mut Sheet, is_unwanted: &dyn Fn(&str) -> bool) -> bool {
    let is_bad = |sheet: &mut Sheet| docs_designs::images_of(sheet).any(|source| is_unwanted(source));
    if !is_bad(sheet) {
        return false;
    }
    let background = sheet.background.take();
    let mut probe = Sheet {
        background,
        ..Sheet::default()
    };
    if !is_bad(&mut probe) {
        sheet.background = probe.background;
    }
    sheet.elements.retain(|element| {
        !is_bad(&mut Sheet {
            elements: vec![element.clone()],
            ..Sheet::default()
        })
    });
    true
}

/// Builds the design through the operations of the editor, so it follows the same rules as one made
/// by hand. An element these refuse is left out instead of stopping the whole import.
fn built(
    mut document: Document,
    sheets: Vec<Sheet>,
    fonts: &Fonts,
    lost: &mut BTreeSet<Loss>,
) -> Result<Document, String> {
    let run = |document: &Document, op: Op| {
        apply(
            document,
            vec![op],
            &mut Context {
                fonts,
                new_id: &mut || laravel::str::random(8),
                strict: true,
            },
        )
    };
    if sheets.is_empty() {
        return Err("This presentation has no slides.".to_owned());
    }
    for (index, mut sheet) in sheets.into_iter().enumerate() {
        let elements = std::mem::take(&mut sheet.elements);
        document = run(
            &document,
            Op::AddPage {
                page: Box::new(sheet),
                index: None,
            },
        )?;
        if index == 0 {
            // The blank slide the document started with.
            document.pages.remove(0);
        }
        let number = document.pages.len();
        let add = |elements: Vec<Element>| Op::Add {
            page: compasify_design::PageRef::Number(number),
            elements,
            index: None,
        };
        if elements.is_empty() {
            continue;
        }
        match run(&document, add(elements.clone())) {
            Ok(next) => document = next,
            Err(_) => {
                for element in elements {
                    match run(&document, add(vec![element])) {
                        Ok(next) => document = next,
                        Err(_) => {
                            lost.insert(Loss::Shapes);
                        }
                    }
                }
            }
        }
    }
    Ok(document)
}
