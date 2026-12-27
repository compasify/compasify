use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use rustybuzz::Face;
use rustybuzz::ttf_parser::GlyphId;

use crate::model::DEFAULT_FONT;

/// The file that draws a character at a weight, if any does.
type Substitutes = HashMap<(char, u16), Option<Chosen>>;
const MAX_SUBSTITUTES: usize = 20_000;

#[derive(Clone)]
struct FontFile {
    family: String,
    weight: u16,
    italic: bool,
    data: Arc<Vec<u8>>,
}

/// The font files texts are drawn with. A text whose font is not here uses the default one.
#[derive(Clone, Default)]
pub struct Fonts {
    files: Vec<FontFile>,
    /// Looking for a character in every file is slow, so what was found is kept.
    substitutes: Arc<Mutex<Substitutes>>,
}

/// One file chosen for a piece of text, and whether it has to be slanted to look italic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub file: usize,
    pub slant: bool,
}

impl Fonts {
    pub fn add(&mut self, family: &str, weight: u16, italic: bool, data: Vec<u8>) -> Result<(), String> {
        if Face::from_slice(&data, 0).is_none() {
            return Err(format!("The file of the font {family} cannot be read."));
        }
        self.substitutes = Arc::default();
        self.files
            .retain(|file| !(file.family == family && file.weight == weight && file.italic == italic));
        self.files.push(FontFile {
            family: family.to_owned(),
            weight,
            italic,
            data: Arc::new(data),
        });
        Ok(())
    }

    pub fn has(&self, family: &str) -> bool {
        self.files.iter().any(|file| file.family == family)
    }

    pub fn face(&self, file: usize) -> Face<'_> {
        Face::from_slice(&self.files[file].data, 0).expect("checked when the font was added")
    }

    pub fn data(&self, file: usize) -> &[u8] {
        &self.files[file].data
    }

    /// The file closest to the wanted weight. A matching slant comes before a matching weight only
    /// while the weights are near, so bold italic text without its own file stays bold.
    pub fn choose(&self, family: &str, weight: u16, italic: bool) -> Option<Chosen> {
        self.files
            .iter()
            .enumerate()
            .filter(|(_, file)| file.family == family)
            .min_by_key(|(_, file)| {
                let slant = if file.italic == italic { 0 } else { 150 };
                // A family may lack upright files, but upright text should not turn italic for its weight.
                let wrong = if file.italic && !italic { 10_000 } else { 0 };
                i32::from(file.weight.abs_diff(weight)) + slant + wrong
            })
            .map(|(index, file)| Chosen {
                file: index,
                slant: italic && !file.italic,
            })
    }

    /// The file to draw `ch` with: the chosen one, else a file of the default font that has it.
    pub fn for_char(&self, wanted: Chosen, weight: u16, ch: char) -> Option<Chosen> {
        let has = |file: usize| self.glyph(file, ch).is_some();
        if ch.is_whitespace() || ch.is_control() || has(wanted.file) {
            return Some(wanted);
        }
        if let Ok(known) = self.substitutes.lock()
            && let Some(found) = known.get(&(ch, weight))
        {
            return *found;
        }
        let found = self
            .choose(DEFAULT_FONT, weight, false)
            .into_iter()
            .chain((0..self.files.len()).map(|file| Chosen { file, slant: false }))
            .find(|chosen| has(chosen.file));
        if let Ok(mut known) = self.substitutes.lock() {
            if known.len() >= MAX_SUBSTITUTES {
                known.clear();
            }
            known.insert((ch, weight), found);
        }
        found
    }

    fn glyph(&self, file: usize, ch: char) -> Option<GlyphId> {
        rustybuzz::ttf_parser::Face::parse(&self.files[file].data, 0)
            .ok()?
            .glyph_index(ch)
    }
}
