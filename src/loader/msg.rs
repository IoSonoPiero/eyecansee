//! The messages of the work in the background to the UI (`Msg`), through the loader's channel.

use std::sync::Arc;

use eframe::egui::ColorImage;

use crate::source::{self, File, Listing};

/// What `Msg::PasteCheck` found: the folder, the items whose name is taken there with the name of the one there, and the
/// files there.
pub type PasteTaken = (String, Vec<(String, String)>, crate::transfer::AsListed);

// `Listed` is over twice the others: a few hundred bytes for each message on its way, soon taken.
#[allow(clippy::large_enum_variant)]
pub enum Msg {
    /// A folder read (`Loader::list`): source base, folder and its listing.
    Listed(String, String, Result<Listing, source::Error>),
    /// The folder a server starts in, once connected (`Loader::home`): source base and folder.
    Home(String, Result<String, source::Error>),
    /// Address handed over by EyeCanSee started again ("" = none): `App::answer_handed` (`single.rs`).
    Open(String),
    /// Connected external devices, sent by `devices::watch` when the list changes.
    Devices(Vec<crate::devices::Device>),
    /// The shares of the network this computer reaches, sent by `network::watch` when they change (#429).
    Network(Vec<crate::network::Share>),
    /// Outcome of mounting a partition: absolute path or error.
    Mounted(Result<String, String>),
    /// `halves`: the picture's halved copies for the viewer (`mipmap`), none for a thumbnail.
    Loaded { generation: u64, index: usize, thumb: bool, image: Result<ColorImage, String>, halves: Vec<ColorImage> },
    /// A 3D model read for the viewer (with its picture in `Loaded`), to turn around in it.
    Mesh { generation: u64, index: usize, mesh: Arc<crate::model::Mesh> },
    /// A CAD drawing read for the viewer (with its picture in `Loaded`), drawn again sharp when zoomed.
    Drawing { generation: u64, index: usize, drawing: Arc<crate::cad::Drawing> },
    /// Something changed in the watched local folder (`App::watch`).
    Changed,
    /// A message about paths of the source `base` (a deletion, a renaming, a restoring, a new
    /// folder): dropped once another source is open, where the same paths are other items
    /// (audit 27/11 F.9, as `Listed` since #282).
    At(String, Box<Msg>),
    /// Outcome of deleting an item (path relative to the source), and how.
    Deleted(String, source::Deletion, Result<(), source::Error>),
    /// Android's trashed files of a trash being emptied, told one by one before it: how many more
    /// deletions to wait for (`messages::Deleting`).
    Deleting(usize),
    /// The trash's own folder deleted, with Android's files still to go: `Deleted` of the trash
    /// comes after them (#437).
    Emptied(String),
    /// Something the grid does not show in the folders about to be deleted (`Loader::check_unseen`):
    /// its name and folder, or `None`; the flag tells which check it answers.
    Unseen(Arc<std::sync::atomic::AtomicBool>, Result<Option<(String, String)>, source::Error>),
    /// Outcome of putting an item back from the trash: its path in the trash, where it went.
    Restored(String, Result<String, source::Error>),
    /// Everything in a trash folder, to put back one at a time (Restore all).
    TrashItems(Vec<String>),
    /// Outcome of renaming an item: old path, new path.
    Renamed(String, Result<String, source::Error>),
    /// New folder made (its path).
    MadeFolder(String, Result<(), source::Error>),
    /// The folder of the paste destination (`Dest::home` asked) and the items whose name is
    /// already there (to ask about), each with the name of the item there, and those files as they are
    /// now (`transfer::question`), or an error, for the check numbered so (`file_dialogs::PASTE_CHECK`).
    PasteCheck(u64, Result<PasteTaken, source::Error>),
    /// End of a copy or move: source items that went away, outcome.
    Pasted(Vec<String>, Result<(), source::Error>),
    /// Copies left to the phone after Cancel, removed or found cut short when the phone was
    /// listed again (`phone_left::tidy`, #354).
    PhoneLeft(Vec<crate::mtp::Tidied>),
    /// Files as they were before their last change, cut short, found so with no folder opened (`job_log`).
    CutShort(Vec<String>),
    /// Outcome of `update::check`: a newer version downloaded and checked, up to date, or an error.
    Update(Result<Option<crate::update::Ready>, String>),
    /// The picture of a page (Save in another format, the editor), with the number it was asked
    /// with (`convert::ask`): the original decoded, its preview with its halved copies and file size.
    Original(u64, Result<(Arc<crate::encode::Original>, crate::mipmap::Halved, u64), String>),
    /// The file of the picture the editor asked for with that number, sent before it: its bytes, and
    /// what it was as they were read. Not of a TIFF of several pages.
    EditRead(u64, Arc<Vec<u8>>, crate::replace::seen::Seen),
    /// The editor's result for the clipboard, for Copy, or why it could not be made (audit 5.15), with
    /// the number of the page that asked for it.
    EditCopy(u64, Result<ColorImage, String>),
    /// The editor's copy of this number offered to the compositor, or why not (`edit_page::own_source`).
    EditOffered(u64, Result<(), String>),
    /// The colour the editor's eyedropper took from the screen (`eyedropper::pick`), with the number
    /// of the page that asked for it.
    EditPicked(u64, Result<[u8; 3], String>),
    /// The viewer's image put on the clipboard, offered to the compositor, or why not (#430).
    ImageCopied(crate::copy_image::Copied),
    /// File > Open from clipboard: the image read, or why there is none (`clip_open`).
    ClipImage(Result<image::RgbaImage, String>),
    /// An image read by the viewer is animated or has several pages: the editor is off for it.
    Animated(String),
    /// How many pages a TIFF read by the viewer, the editor or Save as… has, one too
    /// (`tiff_file::count`, #439).
    Paged(String, usize),
    /// What an image read by the viewer, the editor or Save as… is, its name aside
    /// (`inside::real_name`, #440).
    RealName(String, String),
    /// The same of the files of a turn of the grid, by the number it was asked with (`turn_look`).
    TurnLooked(u64, Vec<(String, String)>),
    /// The frames or pages of such an image, to play or turn in the viewer (`frames::read`).
    Frames(String, Arc<crate::frames::Sequence>),
    /// A PDF read for the viewer, or one of its pages (#396).
    #[cfg(feature = "pdf")]
    Pdf(crate::pdf::Got),
    /// The print window closed with this many pages to print, being made (#385).
    #[cfg(feature = "print")]
    PrintPreparing(usize),
    /// The files of a print with pages read and counted, before the print window (#385).
    #[cfg(feature = "print")]
    PrintCounted(Box<crate::print::Job>),
    /// How a print went (#385).
    #[cfg(feature = "print")]
    Printed(crate::print::Outcome),
    /// The subtitle files beside a video on a phone or a server, copied for its player (#193):
    /// the video's path, the copies with what their names say.
    Subtitles(String, Vec<(std::path::PathBuf, crate::subtitle_files::Beside)>),
    /// The video of a Motion Photo read by the viewer (`motion::video_start`), to play it there.
    Motion(String, Arc<Vec<u8>>),
    /// The part of the sphere a 360° panorama read by the viewer covers (`pano::detect`, #188);
    /// `None`: the picture read is no panorama.
    Pano(String, Option<crate::pano::Pano>),
    /// The image encoded with the options of `generation`, and the encoded file decoded back with
    /// its halved copies (`None`: no decoder for that format in this build).
    Encoded(u64, Result<(Arc<Vec<u8>>, Option<crate::mipmap::Halved>), String>),
    /// A new file written (Save as…, Extract): its place, the path asked for, and the path written or an error.
    Saved(String, String, Result<String, source::Error>),
    /// A 3D model saved in another 3D format: the new file's path, the model's, and what was
    /// read differently from the model (`Mesh::warnings`, #179); or the model's path and why not.
    Exported(Result<(String, String, Vec<&'static str>), (String, String)>),
    /// An encryption or a decryption ended (`crypt_app`, #19), also in a place left meanwhile.
    Crypt(Box<crate::crypt_job::Ended>),
    /// The originals of a destruction cut short that the start could not delete (`crypt_left`).
    OriginalsLeft(Vec<crate::crypt::Remaining>),
    /// Those the user chose to delete that are still there, each with why.
    OriginalsKept(Vec<(crate::crypt::Remaining, crate::crypt::Left)>),
    /// Two CAD drawings compared (`Loader::compare_drawings`); or the name of the one that did
    /// not open and why, `name\u{1}raw` (said by `I18n::compare_failed`).
    Compared(Result<crate::cad_compare::Compared, String>),
    /// "Save" from the viewer, before the confirmation: the source, the image, the turn with the page of a TIFF
    /// it is of (from 0), and the file to write, or an error (`SKIPPED`: not saveable over itself).
    Prepared(String, String, (crate::transform::Turn, usize), Result<super::Made, source::Error>),
    /// The editor's copy or overwrite made, for its confirmation (`edit_page::save`): the file,
    /// its name and what it loses; to the page `asked` (`Window::asked`).
    EditPrepared(u64, Result<Arc<crate::edit_page::Prepared>, source::Error>),
    /// A save of the editor made (once confirmed): its page (`Window::asked`), what was written and
    /// whether over the original.
    EditWritten(u64, crate::edit_page::Written, bool),
    /// The picture of a file the editor saved, for the viewer until the file is read (`held.rs`):
    /// its place and its path.
    Held(String, String, crate::mipmap::Halved),
    /// An image saved over itself after a turn ("Save"): its place, its path and the outcome.
    Replaced(String, String, Result<(), source::Error>),
    /// An image that could not be saved on a phone or server, kept on the computer (`kept.rs`).
    NotReplaced(Box<crate::kept::Kept>),
    /// "Try again" of a kept image sent it through the phone opened anew (`kept::retried`): the
    /// place's address and the new session, for the open folder of that phone (#40).
    Renewed(String, source::Store),
    /// A kept image (its file) saved elsewhere ("Save as…" of its window), as the second: where, or an
    /// error.
    KeptSaved(std::path::PathBuf, std::path::PathBuf, Result<String, source::Error>),
    /// Thumbnails gone from the disk cache (`thumbcache::forget`): their paths.
    Forgotten(Vec<String>),
    /// File > New window did not start one (#130).
    NoNewWindow,
    /// The thumbnail cache emptied (`thumbcache::purge`): the open folder makes them again.
    Purged(String),
    /// Metadata of an image: `None` = no EXIF.
    Meta { generation: u64, index: usize, meta: Result<Option<crate::meta::Meta>, String> },
    /// The details of a file for the line under its thumbnail (#139); `None`: not known yet (its
    /// thumbnail is still to be made, and with it they are saved).
    Info { generation: u64, file: File, info: Option<crate::thumb_details::Info> },
    /// Of the files of a folder being sorted by resolution (#449), asked by `of`: how many pixels
    /// each has, `None` for one that does not say; `sort`: time to put them in order.
    Pixels { of: std::sync::Weak<()>, found: Vec<(crate::thumb_details::Version, Option<u64>)>, sort: bool },
}

/// The message at the end of a save over the original `path` of the place `base`: `NotReplaced` when it failed with the new
/// image kept on the computer.
pub(crate) fn replaced(base: String, path: String, r: Result<(), (source::Error, Option<Box<crate::kept::Kept>>)>) -> Msg {
    match r {
        Err((_, Some(kept))) => Msg::NotReplaced(kept),
        r => Msg::Replaced(base, path, r.map_err(|(e, _)| e)),
    }
}
