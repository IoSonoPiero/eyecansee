//! The details under the thumbnails (#139): which ones the Options ask for, what the grid learns
//! from the file itself (its upright size in pixels, the date it was taken), and the line written
//! under the name. The size on disk and the modification date come from the folder listing.

use serde::{Deserialize, Serialize};

use crate::i18n::I18n;

/// What goes under each thumbnail; at first all of it (Piero, 15/11).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct Details {
    pub name: bool,
    pub pixels: bool,
    pub size: bool,
    pub date: bool,
    /// Of videos and sounds, beside the date.
    pub duration: bool,
    /// Of CAD drawings, the number and revision of the title block (#144), before the size.
    pub drawing: bool,
}

impl Default for Details {
    fn default() -> Self {
        Details { name: true, pixels: true, size: true, date: true, duration: true, drawing: true }
    }
}

/// Which version of a file the details were read from: its path, size and modification date, as
/// the thumbnail cache knows them. A file saved again under the same name (a photo of a server
/// turned and saved) kept the pixels of the one before under its new thumbnail (P8 of 28/11).
pub(crate) type Version = (String, u64, String);

pub(crate) fn version(f: &crate::source::File) -> Version {
    (f.path.clone(), f.size, f.modified.clone())
}

/// How much of a file may be read for its details, when they are not kept yet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Read {
    /// None of it: they are not shown (`Loader::load_infos`).
    No,
    /// Its start only: the details view never reads a file whole for its size in pixels (Piero,
    /// 23/12, #449).
    Start,
    /// All of it when its start does not say, under the thumbnails.
    Whole,
}

/// Below this side the thumbnails are small: only the name stays under them.
pub const MIN_SIDE: f32 = 128.0;

/// What a file says of itself, kept in the thumbnail cache with its thumbnail.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Info {
    /// Width and height as the picture is shown, after the EXIF orientation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixels: Option<[u32; 2]>,
    /// When it was taken (EXIF, IPTC or XMP as the metadata panel reads it, `mwg`; a video's
    /// `creation_time`), ISO as the panel has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken: Option<String>,
    /// Of a video or a sound, as the player writes it ("1:24").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<String>,
    /// Of a CAD drawing, its number ("A-101", `cad_meta::summary`); kept by 0.79.0 and before with
    /// the revision after it ("A-101 rev. C"), shown as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawing: Option<String>,
    /// Of a CAD drawing, its revision ("C").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// Of a TIFF, how many pages it has (#439): one is `Some(1)`, `None` not counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<u32>,
}

impl Info {
    /// From the bytes of an image whose thumbnail, upright, is `thumb` (width, height): the size as it is
    /// shown, by its EXIF, and by the thumbnail where `bytes` is a start without it, and the date taken.
    /// `decoded`: the size of the picture decoded whole for its thumbnail, for the formats whose header
    /// is not read.
    pub fn of(bytes: &[u8], name: &str, thumb: (u32, u32), decoded: Option<[u32; 2]>) -> Info {
        let pixels = crate::decode::header_shown(bytes, name).map(|h| upright(h.size, thumb)).or(decoded);
        let taken = crate::meta::taken(bytes);
        Info { pixels, taken, pages: pages_in(bytes, name), ..Info::default() }
    }

    /// From the metadata panel's reading of a video or a sound (`video_read::video_meta`): its
    /// size as it plays (turned), when it was recorded, how long it lasts.
    pub fn of_video(meta: &crate::meta::Meta) -> Info {
        let field = |label: &str| meta.fields.iter().find(|(_, l, _)| *l == label).map(|(_, _, v)| v.clone());
        let px = |label: &str| field(label).and_then(|v| v.parse::<u32>().ok());
        Info { pixels: px("meta-width").zip(px("meta-height")).map(|(w, h)| [w, h]), taken: field("meta-taken"), duration: field("meta-duration"), ..Info::default() }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&Kept { info: self.clone(), turned: true }).unwrap_or_default()
    }

    /// `None` also for a size of 0 pixels, kept for a video whose size was not found (0.79.0 and
    /// before, `mpv::decoded_size`): never read, so it is read again. So is one almost square kept by
    /// 0.80.0 and before, its sides maybe swapped (QUADR).
    pub fn from_json(s: &str) -> Option<Info> {
        let Kept { info, turned } = serde_json::from_str(s).ok()?;
        let wrong = |p: [u32; 2]| p.contains(&0) || (!turned && almost_square(p));
        (!info.pixels.is_some_and(wrong)).then_some(info)
    }
}

/// `Info` as the cache keeps it.
#[derive(Serialize, Deserialize)]
struct Kept {
    #[serde(flatten)]
    info: Info,
    /// The size was turned by the EXIF, not only as the thumbnail is.
    #[serde(default)]
    turned: bool,
}

/// Whether the thumbnail of a picture of this size is a square, though the picture is not.
fn almost_square([w, h]: [u32; 2]) -> bool {
    let (long, short, side) = (f64::from(w.max(h)), f64::from(w.min(h)), f64::from(crate::loader::THUMB_SIDE));
    w != h && long > side && (short * side / long).round() == side
}

/// The pages of the TIFF `bytes` called `name`, a whole file or its start; `None` when it is not a
/// TIFF, or goes on after `bytes`.
pub(crate) fn pages_in(bytes: &[u8], name: &str) -> Option<u32> {
    use crate::tiff_file::{Error, count, is_tiff, pages};
    match is_tiff(bytes).then(|| pages(&mut std::io::Cursor::new(bytes)))? {
        Err(Error::Cut) => None,
        Ok(p) if p.cut => None,
        // A RAW photo under a TIFF's name: one picture, not to be counted again.
        _ => Some(count(bytes, name).map_or(1, |n| n as u32)),
    }
}

/// `size` swapped when the thumbnail is the other way round (portrait against landscape).
fn upright(size: [u32; 2], (tw, th): (u32, u32)) -> [u32; 2] {
    let [w, h] = size;
    if w != h && tw != th && (w > h) != (tw > th) { [h, w] } else { [w, h] }
}

/// Which date the line shows: the one the photo was taken, or the file's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DateKind {
    /// A photo's date taken.
    Taken,
    /// A video's or a sound's date recorded.
    Recorded,
    Modified,
}

/// The rows under a thumbnail, each in its place in every cell: the name, the dimensions and size
/// on one row ("1920 × 1080 · 350 KB"), the date on its own (with the time it is too long beside
/// them: Piero, 15/11).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rows {
    pub name: bool,
    pub measures: bool,
    pub date: bool,
}

impl Rows {
    /// Small thumbnails (`big` false), or nothing ticked: only the name. The duration goes on the
    /// date's row ("01/11/2026 14:43 · 1:24"): beside dimensions and size it was cut.
    pub fn of(d: &Details, big: bool) -> Rows {
        let (measures, date) = ((d.pixels || d.size || d.drawing) && big, (d.date || d.duration) && big);
        Rows { name: d.name || !(measures || date), measures, date }
    }

    pub fn count(&self) -> usize {
        usize::from(self.name) + usize::from(self.measures) + usize::from(self.date)
    }
}

/// The row of dimensions and size, the chosen ones joined by a dot; `None` with nothing to write
/// for this file. `pixels` and `size` already in words, `None` where they do not apply (no pixels
/// for a sound); a drawing's number and revision first.
pub fn measures(d: &Details, drawing: Option<String>, pixels: Option<String>, size: Option<String>) -> Option<String> {
    let parts: Vec<String> = [drawing.filter(|_| d.drawing), pixels.filter(|_| d.pixels), size.filter(|_| d.size)].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// "1920 × 1080".
pub fn pixels_text(i18n: &I18n, [w, h]: [u32; 2]) -> String {
    i18n.t_args("thumb-pixels", &[("w", &w.to_string()), ("h", &h.to_string())])
}

/// The tip over the date: which date it is.
pub fn date_tip(i18n: &I18n, kind: DateKind, date: &str) -> String {
    let id = match kind {
        DateKind::Taken => "thumb-taken-on",
        DateKind::Recorded => "thumb-recorded-on",
        DateKind::Modified => "thumb-modified-on",
    };
    i18n.t_args(id, &[("date", date)])
}

impl crate::App {
    /// The rows under the thumbnails.
    pub(crate) fn detail_rows(&self) -> Rows {
        Rows::of(&self.settings.thumb_details, self.thumb_size >= MIN_SIDE)
    }

    /// The details of the files `files` (indices among the images, those on screen) asked once each,
    /// when the line, or the details view, shows something read from the file; those of a TIFF always, for the number of
    /// its pages (#439), but then only from the cache (`Loader::load_infos`).
    pub(crate) fn ask_infos(&mut self, files: std::ops::Range<usize>) {
        let rows = self.detail_rows();
        let d = self.settings.thumb_details;
        let shown = rows.measures && (d.pixels || d.drawing) || rows.date && (d.date || d.duration);
        // The details view always shows the resolution, whatever is chosen under the thumbnails.
        let read = match () {
            _ if self.details_view() => Read::Start,
            _ if shown => Read::Whole,
            _ => Read::No,
        };
        let Some(loader) = &self.loader else { return };
        let Some(Ok(listing)) = self.listings.get(&self.dir) else { return };
        let wanted: Vec<_> = listing.files.get(files).unwrap_or_default().iter().filter(|f| read != Read::No || crate::thumb_queue::tiff_name(&f.path)).filter(|f| !self.thumb_state.thumb_infos.contains_key(&version(f)) && !self.thumb_state.info_asked.contains(&version(f))).cloned().collect();
        if wanted.is_empty() {
            return;
        }
        self.thumb_state.info_asked.extend(wanted.iter().map(version));
        loader.load_infos(self.generation, wanted, read);
    }

    /// The row of dimensions and size of `file`, and the row of its date and duration, with the tip
    /// over the date saying which date it is. What is known is shown at once, the rest as it
    /// comes: the modification date until the date taken is read.
    pub(crate) fn details_of(&self, file: &crate::source::File) -> (Option<String>, Option<(String, Option<String>)>) {
        let d = self.settings.thumb_details;
        let info = self.thumb_state.thumb_infos.get(&version(file));
        let pixels = info.and_then(|i| i.pixels).map(|p| pixels_text(&self.i18n, p));
        let drawing = info.and_then(|i| drawing_text(&self.i18n, i));
        let measures = measures(&d, drawing, pixels, Some(self.human_size(file.size)));
        let date = info
            .and_then(|i| i.taken.as_deref())
            .map(|t| (self.meta_value("meta-taken", t), if crate::decode::is_played(&file.path) { DateKind::Recorded } else { DateKind::Taken }))
            .or_else(|| self.file_date(&file.modified).map(|m| (m, DateKind::Modified)))
            .filter(|_| d.date);
        let duration = info.and_then(|i| i.duration.clone()).filter(|_| d.duration);
        let tip = date.as_ref().map(|(t, kind)| date_tip(&self.i18n, *kind, t));
        let parts: Vec<String> = [date.map(|(t, _)| t), duration].into_iter().flatten().collect();
        (measures, (!parts.is_empty()).then(|| (parts.join(" · "), tip)))
    }


}

/// Of a CAD drawing, its number and revision as shown: "A-101 rev. C".
fn drawing_text(i18n: &crate::i18n::I18n, info: &Info) -> Option<String> {
    let revision = info.revision.as_deref().map(|r| i18n.t_args("thumb-revision", &[("revision", r)]));
    let parts: Vec<String> = [info.drawing.clone(), revision].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// N55.9: "rev." comes from the language, no more kept with the thumbnail; what 0.79.0 kept
    /// is shown as it was.
    #[test]
    fn n55_9_the_revision_in_the_language() {
        let kept = |json: &str| Info::from_json(json).unwrap();
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let text = |json: &str| drawing_text(&i18n, &kept(json));
            assert_eq!(text(r#"{"drawing":"A-101","revision":"C"}"#).as_deref(), Some("A-101 rev. C"));
            assert_eq!(text(r#"{"drawing":"A-101 rev. C"}"#).as_deref(), Some("A-101 rev. C"));
            assert_eq!(text(r#"{"revision":"4"}"#).as_deref(), Some("rev. 4"));
            assert_eq!(text(r#"{"drawing":"T3"}"#).as_deref(), Some("T3"));
            assert_eq!(text("{}"), None);
        }
    }

    #[test]
    fn the_rows() {
        let all = Details { name: true, pixels: true, size: true, date: true, duration: true, drawing: true };
        let (px, kb) = (Some("1920 × 1080".to_string()), Some("350 KB".to_string()));
        assert_eq!(measures(&all, None, px.clone(), kb.clone()).as_deref(), Some("1920 × 1080 · 350 KB"));
        // Only what is chosen; a sound has no pixels: the size stays.
        assert_eq!(measures(&Details { pixels: false, ..all }, None, px.clone(), kb.clone()).as_deref(), Some("350 KB"));
        assert_eq!(measures(&all, None, None, kb.clone()).as_deref(), Some("350 KB"));
        // A drawing's number and revision before its size, if chosen.
        let number = Some("A-101 rev. C".to_string());
        assert_eq!(measures(&all, number.clone(), None, kb.clone()).as_deref(), Some("A-101 rev. C · 350 KB"));
        assert_eq!(measures(&Details { drawing: false, ..all }, number.clone(), None, kb.clone()).as_deref(), Some("350 KB"));
        let name_only = Details { name: true, pixels: false, size: false, date: false, duration: false, drawing: false };
        assert_eq!(measures(&name_only, number, px, kb), None);
        // The rows: name, measures, date; small thumbnails or nothing ticked, the name alone.
        assert_eq!(Rows::of(&all, true), Rows { name: true, measures: true, date: true });
        assert_eq!(Rows::of(&all, true).count(), 3);
        assert_eq!(Rows::of(&all, false), Rows { name: true, measures: false, date: false });
        assert_eq!(Rows::of(&Details { name: false, ..name_only }, true), Rows { name: true, measures: false, date: false });
        assert_eq!(Rows::of(&Details { name: false, date: true, ..name_only }, true).count(), 1);
        // The duration alone takes the date's row; the drawing's number alone the measures' row.
        assert_eq!(Rows::of(&Details { duration: true, ..name_only }, true), Rows { name: true, measures: false, date: true });
        assert_eq!(Rows::of(&Details { drawing: true, ..name_only }, true), Rows { name: true, measures: true, date: false });
    }

    /// A format whose header is not read (an SGI, a PCX…): the size of the picture decoded for
    /// its thumbnail.
    #[test]
    fn size_of_a_rare_format() {
        let info = Info::of(b"not a header anyone reads", "x.rgb", (256, 192), Some([800, 600]));
        assert_eq!(info.pixels, Some([800, 600]));
        assert_eq!(Info::of(b"", "x.rgb", (256, 192), None).pixels, None);
    }

    #[test]
    fn info_of_a_video() {
        use crate::meta::{Group, Meta};
        let meta = Meta {
            fields: vec![
                (Group::Shot, "meta-taken", "2026-10-09 17:48:35".into()),
                (Group::Shot, "meta-duration", "1:24".into()),
                (Group::Image, "meta-width", "1080".into()),
                (Group::Image, "meta-height", "1920".into()),
            ],
            gps: None,
        };
        assert_eq!(Info::of_video(&meta), Info { pixels: Some([1080, 1920]), taken: Some("2026-10-09 17:48:35".into()), duration: Some("1:24".into()), ..Info::default() });
        // A sound: no pixels.
        let sound = Meta { fields: vec![(Group::Shot, "meta-duration", "3:00".into())], gps: None };
        assert_eq!(Info::of_video(&sound), Info { duration: Some("3:00".into()), ..Info::default() });
    }

    #[test]
    fn upright_as_the_thumbnail() {
        // A phone photo stored 4000 × 3000 with "turn by a quarter": its thumbnail stands.
        assert_eq!(upright([4000, 3000], (192, 256)), [3000, 4000]);
        assert_eq!(upright([4000, 3000], (256, 192)), [4000, 3000]);
        // Square ones never swap.
        assert_eq!(upright([1000, 1000], (100, 200)), [1000, 1000]);
        assert_eq!(upright([4000, 3000], (256, 256)), [4000, 3000]);
    }

    #[test]
    fn info_of_a_jpeg_and_back() {
        let mut bytes = Vec::new();
        image::DynamicImage::new_rgb8(64, 32).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Jpeg).unwrap();
        let info = Info::of(&bytes, "a.jpg", (64, 32), None);
        assert_eq!(info, Info { pixels: Some([64, 32]), ..Info::default() });
        assert_eq!(Info::from_json(&info.to_json()), Some(info));
        // A cache row of another version (fields more or fewer) still reads.
        assert_eq!(Info::from_json(r#"{"pixels":[3,2],"later":1}"#).unwrap().pixels, Some([3, 2]));
        assert_eq!(Info::from_json("{}"), Some(Info::default()));
        // A video's size kept as 0 × 0 (0.79.0, Piero, 24/12): as never read, so it is read again;
        // one with no size is kept.
        assert_eq!(Info::from_json(r#"{"pixels":[0,0],"duration":"0:02"}"#), None);
        assert_eq!(Info::from_json(r#"{"pixels":null,"duration":"0:02"}"#).map(|i| i.pixels), Some(None));
    }

    #[test]
    fn options_of_an_older_version() {
        let d: Details = serde_json::from_str("{}").unwrap();
        assert_eq!(d, Details::default());
        // A choice saved before: what is there stays, what is missing is on, as at first.
        let d: Details = serde_json::from_str(r#"{"size":false}"#).unwrap();
        assert!(d.name && !d.size && d.pixels && d.date && d.duration);
    }

    #[test]
    fn texts_in_each_language() {
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            assert_eq!(pixels_text(&i18n, [1920, 1080]), "1920 × 1080");
            for kind in [DateKind::Taken, DateKind::Recorded, DateKind::Modified] {
                let tip = date_tip(&i18n, kind, "14/11/2026");
                assert!(tip.contains("14/11/2026") && !tip.contains("thumb-"), "{lang}: {tip}");
            }
        }
    }

    /// P8 of 28/11: a photo of a server turned and saved under the same name got its new thumbnail
    /// (3000 × 1749) with the pixels of the one before under it (1920 × 1920). The details hold for
    /// the version of the file they were read from: size and date.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn details_of_the_file_saved_again() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("thumb_details::tests::details_of_the_file_saved_again") {
            return;
        }
        let dir = folder("details-version", &["a.png"]);
        let mut h = Harness::new(&dir);
        let before = h.app.files()[0].clone();
        h.app.thumb_state.thumb_infos.insert(version(&before), Info { pixels: Some([1920, 1920]), ..Default::default() });
        let pixels = |h: &Harness, f: &crate::source::File| h.app.details_of(f).0.unwrap_or_default();
        assert!(pixels(&h, &before).contains("1920"), "the details of the file read: {}", pixels(&h, &before));
        let saved = crate::source::File { size: before.size + 1000, modified: "later".into(), ..before.clone() };
        assert!(!pixels(&h, &saved).contains("1920"), "the file saved again shows the pixels of the one before: {}", pixels(&h, &saved));
    }
}
