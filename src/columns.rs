//! The columns of the details view (#449), without the interface: what each one says of a file or
//! of a folder, how wide it is and which ones fit in the width there is.

use crate::settings::SortBy;
use crate::source::{self, File};
use crate::thumb_details::{Info, pixels_text};
use crate::i18n::I18n;

/// The columns, in the order they are shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Column {
    Name,
    Type,
    Size,
    Pixels,
    /// The file's own date, the one it is sorted by; when a photo was taken is in its hint.
    Date,
}

/// The name keeps at least this, its picture included; under it the other columns go.
const NAME_LEAST: f32 = 220.0;

/// The columns that go when there is no room for all, the first to go first.
const GONE: [Column; 4] = [Column::Type, Column::Pixels, Column::Date, Column::Size];

impl Column {
    pub(crate) const ALL: [Column; 5] = [Column::Name, Column::Type, Column::Size, Column::Pixels, Column::Date];

    /// Fluent id of its title: as in "Sort by", where it is there.
    pub(crate) fn label(self) -> &'static str {
        self.sort().map_or("column-resolution", SortBy::label)
    }

    /// The order a click on its title gives; none of these for the resolution, which has its own
    /// (`pixel_order`).
    pub(crate) fn sort(self) -> Option<SortBy> {
        match self {
            Column::Name => Some(SortBy::Name),
            Column::Type => Some(SortBy::Type),
            Column::Size => Some(SortBy::Size),
            Column::Pixels => None,
            Column::Date => Some(SortBy::Date),
        }
    }

    /// Numbers end at the right of their column, one under the other.
    pub(crate) fn at_right(self) -> bool {
        matches!(self, Column::Size | Column::Pixels)
    }

    /// Its width, with the room at its sides; the name takes what the others leave.
    fn width(self) -> f32 {
        match self {
            Column::Name => 0.0,
            Column::Type => 100.0,
            Column::Size => 120.0,
            Column::Pixels => 130.0,
            Column::Date => 160.0,
        }
    }
}

/// A column where it is drawn: from `start` to `end`, in points from the left of the row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Place {
    pub(crate) column: Column,
    pub(crate) start: f32,
    pub(crate) end: f32,
}

/// The columns that fit in a row `width` wide, and where.
pub(crate) fn places(width: f32) -> Vec<Place> {
    let mut shown = Column::ALL.to_vec();
    let taken = |shown: &[Column]| shown.iter().map(|c| c.width()).sum::<f32>();
    for gone in GONE {
        if width - taken(&shown) >= NAME_LEAST {
            break;
        }
        shown.retain(|c| *c != gone);
    }
    let mut start = 0.0;
    let name = (width - taken(&shown)).max(0.0);
    let place = |column: Column| {
        let from = start;
        start += if column == Column::Name { name } else { column.width() };
        Place { column, start: from, end: start }
    };
    shown.into_iter().map(place).collect()
}

/// What the columns after the name say of an item; nothing where it does not apply or is not
/// known yet.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct Texts {
    kind: String,
    size: String,
    pixels: String,
    date: String,
}

impl Texts {
    /// Of a file: its extension, its size, its size in pixels once known (`info`), its date.
    pub(crate) fn of_file(i18n: &I18n, file: &File, info: Option<&Info>) -> Texts {
        let kind = source::name(&file.path).rsplit_once('.').map(|(_, e)| e.to_uppercase()).unwrap_or_default();
        let pixels = info.and_then(|i| i.pixels).map(|p| pixels_text(i18n, p)).unwrap_or_default();
        Texts { kind, size: crate::human::size(i18n, file.size), pixels, date: date(i18n, &file.modified) }
    }

    /// Of a folder, changed at `modified` ("" when the place does not say).
    pub(crate) fn of_folder(i18n: &I18n, modified: &str) -> Texts {
        Texts { kind: i18n.t("column-folder"), date: date(i18n, modified), ..Texts::default() }
    }

    /// The text of `column`; none for the name, which is the item's.
    pub(crate) fn get(&self, column: Column) -> &str {
        match column {
            Column::Name => "",
            Column::Type => &self.kind,
            Column::Size => &self.size,
            Column::Pixels => &self.pixels,
            Column::Date => &self.date,
        }
    }

    /// The item said in one line, for a screen reader: `name`, then what the columns `shown` say.
    pub(crate) fn said(&self, name: &str, shown: &[Place]) -> String {
        let texts = shown.iter().map(|p| self.get(p.column)).filter(|t| !t.is_empty());
        std::iter::once(name).chain(texts).collect::<Vec<_>>().join(", ")
    }
}

fn date(i18n: &I18n, modified: &str) -> String {
    crate::human::date(i18n, modified).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> File {
        File { path: path.into(), size: 4_089_123, modified: "1776333600".into() }
    }

    /// What the columns say of a file, in the language's words; the resolution only once known.
    #[test]
    fn texts_of_a_file() {
        let it = I18n::new("it");
        let photo = file("made.up/A photo.of mine.jpeg");
        let t = Texts::of_file(&it, &photo, None);
        assert_eq!((t.get(Column::Type), t.get(Column::Size), t.get(Column::Pixels)), ("JPEG", "3,9\u{a0}MB", ""));
        assert_eq!(t.get(Column::Date), crate::human::date(&it, "1776333600").unwrap());
        assert_eq!(t.get(Column::Name), "", "the name is the item's");
        let known = Info { pixels: Some([4000, 3000]), taken: Some("2020-01-01 10:00:00".into()), ..Info::default() };
        let t = Texts::of_file(&it, &photo, Some(&known));
        assert_eq!(t.get(Column::Pixels), "4000 × 3000");
        assert!(t.get(Column::Date).contains("2026"), "the file's date, not the date taken: {:?}", t.get(Column::Date));
        // A sound: its details are known, and have no size in pixels.
        assert_eq!(Texts::of_file(&it, &file("a.mp3"), Some(&Info::default())).get(Column::Pixels), "");
        // Without an extension (a dot in the folder's name is not one), without a date.
        let bare = Texts::of_file(&it, &File { modified: String::new(), ..file("made.up/scan") }, None);
        assert_eq!((bare.get(Column::Type), bare.get(Column::Date)), ("", ""));
    }

    #[test]
    fn texts_of_a_folder() {
        for (lang, kind) in [("it", "Cartella"), ("en", "Folder")] {
            let i18n = I18n::new(lang);
            let t = Texts::of_folder(&i18n, "1776333600");
            assert_eq!((t.get(Column::Type), t.get(Column::Size), t.get(Column::Pixels)), (kind, "", ""));
            assert_eq!(t.get(Column::Date), crate::human::date(&i18n, "1776333600").unwrap());
            assert_eq!(Texts::of_folder(&i18n, "").get(Column::Date), "", "a phone that does not say");
        }
    }

    /// The titles are those of "Sort by" but for the resolution, whose order is not there.
    #[test]
    fn titles() {
        let titles = |lang| Column::ALL.map(|c| I18n::new(lang).t(c.label()));
        assert_eq!(titles("it"), ["Nome", "Tipo", "Dimensione", "Risoluzione", "Data di modifica"]);
        assert_eq!(titles("en"), ["Name", "Type", "Size", "Resolution", "Date modified"]);
        assert_eq!(Column::ALL.map(Column::sort), [Some(SortBy::Name), Some(SortBy::Type), Some(SortBy::Size), None, Some(SortBy::Date)]);
    }

    /// Narrower and narrower: Type goes, then Resolution, Date, Size; the name keeps its least
    /// and takes all that is left, and the columns fill the row to its end.
    #[test]
    fn columns_that_fit() {
        use Column::*;
        let mut seen: Vec<Vec<Column>> = Vec::new();
        for width in (0..1600).rev().map(|w| w as f32) {
            let places = places(width);
            let shown: Vec<Column> = places.iter().map(|p| p.column).collect();
            assert_eq!((places[0].column, places[0].start), (Name, 0.0));
            assert!(places.windows(2).all(|w| w[0].end == w[1].start), "{width}: {places:?}");
            assert!((places.last().unwrap().end - width).abs() < 0.01, "{width}: {places:?}");
            assert!(shown == [Name] || places[0].end >= NAME_LEAST, "{width}: {places:?}");
            if seen.last() != Some(&shown) {
                seen.push(shown);
            }
        }
        assert_eq!(seen, [vec![Name, Type, Size, Pixels, Date], vec![Name, Size, Pixels, Date], vec![Name, Size, Date], vec![Name, Size], vec![Name]]);
    }

    #[test]
    fn said_in_one_line() {
        let i18n = I18n::new("en");
        let known = Info { pixels: Some([40, 30]), ..Info::default() };
        let t = Texts::of_file(&i18n, &File { size: 2048, modified: String::new(), ..file("a.png") }, Some(&known));
        assert_eq!(t.said("a.png", &places(1000.0)), "a.png, PNG, 2\u{a0}KB, 40 × 30");
        assert_eq!(t.said("a.png", &places(100.0)), "a.png");
        assert_eq!(Texts::of_folder(&i18n, "").said("Sea", &places(1000.0)), "Sea, Folder");
    }
}
