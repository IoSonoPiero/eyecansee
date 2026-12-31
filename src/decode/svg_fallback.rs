//! The font usvg takes for a letter the font of a text lacks, chosen as usvg chooses it
//! (`FontResolver::default_fallback_selector`) but from a table of the letters of each font, made
//! once: usvg opens every font again for each such letter of each piece of text, 3 ms a letter
//! with 300 fonts (audit 0.80.0, E.34).

use std::sync::{Arc, OnceLock};

use resvg::usvg::fontdb::{Database, ID};

/// The letters a font has: ranges, first and last, in order.
type Letters = Vec<(u32, u32)>;

/// For each of the system's fonts (`super::FONTS`), in their order, its letters.
static LETTERS: OnceLock<Vec<(ID, Letters)>> = OnceLock::new();

/// The letters of the font `id` of `db`; none if it cannot be read.
fn letters(db: &Database, id: ID) -> Letters {
    let read = |data: &[u8], index: u32| {
        let font = skrifa::FontRef::from_index(data, index).ok()?;
        let map = skrifa::charmap::Charmap::new(&font);
        // As `Charmap::map` answers: not for the glyph of the letters it lacks, and the first 256
        // asked one by one (a font of symbols has them elsewhere).
        let listed = map.mappings().filter(|(_, glyph)| *glyph != skrifa::GlyphId::NOTDEF).map(|(c, _)| c);
        let mut all: Vec<u32> = listed.chain((0..=0xFFu32).filter(|c| map.map(*c).is_some())).collect();
        all.sort_unstable();
        let mut ranges = Letters::new();
        for c in all {
            match ranges.last_mut() {
                Some(last) if last.1 + 1 >= c => last.1 = c,
                _ => ranges.push((c, c)),
            }
        }
        Some(ranges)
    };
    db.with_face_data(id, read).flatten().unwrap_or_default()
}

/// Whether `c` is among `letters`.
fn has(letters: &[(u32, u32)], c: char) -> bool {
    letters.get(letters.partition_point(|r| r.1 < c as u32)).is_some_and(|r| r.0 <= c as u32)
}

/// The first font of `db` that has `c`, is none of `used` and is as the first of them in style,
/// weight or width: what usvg's own choice gives. For a database that is not the system's fonts
/// usvg's own is asked.
pub(super) fn fallback(c: char, used: &[ID], db: &mut Arc<Database>) -> Option<ID> {
    if !super::FONTS.get().is_some_and(|fonts| Arc::ptr_eq(fonts, db)) {
        return (resvg::usvg::FontResolver::default_fallback_selector())(c, used, db);
    }
    let fonts = LETTERS.get_or_init(|| db.faces().map(|face| (face.id, letters(db, face.id))).collect());
    let base = db.face(*used.first()?)?;
    let like = |id: ID| db.face(id).is_some_and(|face| base.style == face.style || base.weight == face.weight || base.stretch == face.stretch);
    fonts.iter().find(|(id, letters)| !used.contains(id) && has(letters, c) && like(*id)).map(|(id, _)| *id)
}

#[cfg(test)]
mod tests {
    /// Audit 0.80.0, E.34: for letters of many scripts, and for one no font has, the font chosen for
    /// what the program draws is the one usvg's own way chooses, among the fonts of this system, but
    /// from the table; and the table says of each font what the font says itself.
    #[test]
    fn e34_the_same_font_as_usvg_chooses() {
        let options = crate::decode::usvg_options();
        let mut db = options.fontdb;
        let Some(base) = db.faces().next().map(|face| face.id) else { return crate::test_skip::skip("no fonts") };
        let theirs = resvg::usvg::FontResolver::default_fallback_selector();
        // The last two are of the areas for private use: made up, in no font.
        for c in ['a', 'я', 'λ', '漢', 'か', '한', 'ب', 'א', 'ก', '😀', '\u{f0041}', '\u{10fffd}'] {
            assert_eq!((options.font_resolver.select_fallback)(c, &[base], &mut db), theirs(c, &[base], &mut db), "{c:?}");
        }
        assert!(super::LETTERS.get().is_some(), "not from the table");
        for face in db.faces().take(40) {
            let table = super::letters(&db, face.id);
            let said = |c: char| db.with_face_data(face.id, |data, index| skrifa::charmap::Charmap::new(&skrifa::FontRef::from_index(data, index).ok()?).map(c)).flatten().is_some();
            let differ = (0x20u32..0x30000).step_by(7).chain(0x20..0x100).filter_map(char::from_u32).filter(|c| said(*c) != super::has(&table, *c)).count();
            assert_eq!(differ, 0, "{:?}", face.families);
        }
    }
}
