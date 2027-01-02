//! Errors said plainly. The detail of an error (`source::Error`) is often the raw text of OpenDAL
//! or of the system: "PermissionDenied (permanent) at write, context: { …, path: a/b.jpg, … } =>
//! permission denied, source: Permission denied (os error 13)" in the error bar said nothing to
//! the user (2026-11-10). Here the common kinds become a sentence with the file name, the raw text
//! goes to the log. One place for every error shown (`I18n::error`), whatever produced it.

use std::io::ErrorKind;

use crate::i18n::I18n;
use crate::save_dialogs::md;
use crate::source::{self, NOT_FOUND};

mod codes;
mod told;
pub(crate) use codes::{cancelled, os_code};
use codes::{of_hresult, trash_unsaid};
use told::{OWN_LINE, failed_told};
pub(crate) use told::{JOB_FAILED_OTHER, JOB_UNREADABLE, REFUSED_NAME, TOLD, job_failed, refused_name, said};

/// The error of a file that could not be decoded (Convert…, Resize…): with `name\u{1}raw`
/// (`not_opened`), said as the viewer says it (`I18n::not_opened`).
pub(crate) const NOT_OPENED: &str = "batch-not-opened";

/// The error of the file `name` that could not be decoded, with the library's text `e`.
pub(crate) fn not_opened(name: &str, e: impl std::fmt::Display) -> (&'static str, String) {
    (NOT_OPENED, format!("{name}\u{1}{e}"))
}

/// A file a server stopped sending before its end (`ftp::cut_short`), with `name\u{1}answer`:
/// the sentence with the name, and the server's answer under it as the detail ("Connection
/// error: early eof" said nothing to the user, L17 of 2026-11-21).
pub(crate) const SERVER_CUT: &str = "error-server-cut";

/// A file a paste would replace that the trash refused (#377): the paste of it stopped, the file
/// unchanged; sent as "name\u{1}why", said with the name, as `SERVER_CUT`.
pub(crate) const REPLACED_TRASH: &str = "error-replaced-trash";

/// A new file not written because the folder cannot hold its name, with the name: one of a
/// phone or a server that Windows does not take (`source::new_name_fits`, audit 2.4). Said as
/// the system's own refusal of a name (`Kind::BadName`).
pub(crate) const NAME_NOT_HERE: &str = "fault-bad-name";

/// A file not copied because the disk of arrival (FAT) holds none so large, with the name: told
/// before the copy (`transfer::fat`), as the system's own refusal after 4 GB (`Kind::TooLarge`).
pub(crate) const TOO_LARGE_HERE: &str = "fault-too-large";

/// The refusals told before the system gives them, sent with the name alone.
fn foreseen(id: &str) -> Option<Kind> {
    match id {
        NAME_NOT_HERE => Some(Kind::BadName),
        TOO_LARGE_HERE => Some(Kind::TooLarge),
        _ => None,
    }
}

/// A transfer whose connection was lost once its data had started moving (`ftp::once`): not
/// tried again, the chunks sent are gone. Sent as "name\u{1}", said with the name, as `SERVER_CUT`.
pub(crate) const TRANSFER_LOST: &str = "error-transfer-lost";

/// A file of this computer that ended before its size while it was read (`Store::send`), changed
/// by another program meanwhile: "name\u{1}", as `SERVER_CUT`.
pub(crate) const FILE_SHRANK: &str = "error-file-shrank";

/// A file longer than the size read before its copy (`source::grown`), still being written by
/// another program: "name\u{1}", as `SERVER_CUT`.
pub(crate) const FILE_GREW: &str = "error-file-grew";
/// A file of a server written in after its copy, as long as before (`transfer::last_look`). The same.
pub(crate) const FILE_CHANGED: &str = "error-file-changed";

/// A link to a folder that is no longer one when a move removes it (`Store::remove_link`): it is
/// left where it is. "name\u{1}", as `SERVER_CUT`.
pub(crate) const NOT_A_LINK: &str = "error-not-a-link";

/// A file read whole past the size the server gave (`ftp::Server::read_within`), sent as
/// "name\u{1}bytes": said with the name and the size.
pub(crate) const LONGER_THAN_SAID: &str = "error-longer-than-said";

/// The same without a size from the server, past half of the memory: "name\u{1}bytes", the half.
pub(crate) const OVER_HALF_MEMORY: &str = "error-over-half-memory";

/// A rename of the capitals only on a phone or a server (`Store::rename_capitals`, #434) whose
/// second step and way back both failed: the item is whole under the hidden name of the step,
/// in the same folder. "name\u{1}", as `SERVER_CUT`, the name the hidden one (Piero, 11/12).
pub(crate) const RENAME_LEFT: &str = "error-rename-left";

/// `RENAME_LEFT` for a folder (audit 15/12 F.1: the sentence said "the file is intact").
pub(crate) const RENAME_LEFT_FOLDER: &str = "error-rename-left-folder";

/// A file written over in place (`replace::over`) whose disk took neither the new bytes nor those of
/// before again: "name\u{1}path", the path of the whole copy of it kept on this computer.
pub(crate) const REPLACE_LOST: &str = "error-replace-lost";

/// A file already in the trash whose new one could not take its place, and which did not come back
/// (`replaced::not_back`): "name\u{1}detail", as `REPLACED_TRASH`.
pub(crate) const REPLACED_NOT_BACK: &str = "error-replaced-not-back";

/// Errors sent as "name\u{1}detail": the name goes in the sentence, the detail under it.
fn with_name(id: &str) -> bool {
    [SERVER_CUT, REPLACED_TRASH, REPLACED_NOT_BACK, TRANSFER_LOST, FILE_SHRANK, FILE_GREW, FILE_CHANGED, NOT_A_LINK, RENAME_LEFT, RENAME_LEFT_FOLDER, crate::edit::save::ANIMATED, crate::save_lock::BUSY].contains(&id)
}

/// The errors sent as "name\u{1}bytes" (`LONGER_THAN_SAID`): their sentence with the name and the
/// size, said as the program says sizes, or as it is when it is one in pixels (`COPY_TOO_LARGE`);
/// `None` for the others. `bold`: for a message window (`error_md`), the name in bold and kept as it
/// is; otherwise plain (`I18n::t_plain`).
fn with_size(i18n: &I18n, id: &str, detail: &str, bold: bool) -> Option<String> {
    let (name, bytes) = detail.split_once('\u{1}').filter(|_| [LONGER_THAN_SAID, OVER_HALF_MEMORY, crate::batch::COPY_TOO_LARGE].contains(&id))?;
    let size = bytes.parse().map_or_else(|_| bytes.to_string(), |n| crate::human::size(i18n, n));
    Some(match bold {
        true => i18n.t_args(id, &[("name", &md(name)), ("size", &size)]),
        false => i18n.t_plain(id, &[("name", name), ("size", &size)]),
    })
}

/// The sentence of `REPLACE_LOST`, with the name and the path; `None` for the others. `bold`: as in
/// `with_size`.
fn with_path(i18n: &I18n, id: &str, detail: &str, bold: bool) -> Option<String> {
    let (name, path) = detail.split_once('\u{1}').filter(|_| id == REPLACE_LOST)?;
    Some(match bold {
        true => i18n.t_args(id, &[("name", &md(name)), ("path", &md(path))]),
        false => i18n.t_plain(id, &[("name", name), ("path", path)]),
    })
}

/// The words in brief of a refusal of the system the user can act on (no permission, a disk
/// read-only or full), as ids of `TOLD`, for an error that travels as text (`download_fault`).
pub(crate) fn io_brief(e: &std::io::Error) -> Option<&'static str> {
    Kind::of_io(e.kind()).filter(|k| matches!(k, Kind::Denied | Kind::ReadOnly | Kind::NoSpace)).map(Kind::brief_id)
}

/// What went wrong, as the user can act on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Denied,
    ReadOnly,
    NoSpace,
    /// No space for the hidden new version of a file being replaced (#90): the disk needs room
    /// for a second copy of the file while it is replaced.
    NoSpaceToReplace,
    TooLarge,
    NotFound,
    Exists,
    InUse,
    BadName,
    /// The disk or the stick gone (`disk_gone`), not a phone nor the disk of a server.
    Unplugged,
    /// The trash of a disk that is a link, which nothing goes to (`trash::system::BIN_IS_LINK`).
    TrashLink,
    /// A phone gone or answering no more, with the id that says it, whole also where a few words
    /// go (`mtp::in_words`).
    Phone(&'static str),
}

impl Kind {
    /// The Fluent id of its sentence.
    fn id(self) -> &'static str {
        match self {
            Kind::Denied => "fault-denied",
            Kind::ReadOnly => "fault-read-only",
            Kind::NoSpace => "fault-no-space",
            Kind::NoSpaceToReplace => "fault-no-space-replace",
            Kind::TooLarge => "fault-too-large",
            Kind::NotFound => "fault-not-found",
            Kind::Exists => "fault-exists",
            Kind::InUse => "fault-in-use",
            Kind::BadName => "fault-bad-name",
            Kind::Unplugged => "fault-unplugged",
            Kind::TrashLink => "fault-trash-link",
            Kind::Phone(id) => id,
        }
    }

    /// The Fluent id of its few words (`I18n::brief`), as an id of `TOLD`.
    fn brief_id(self) -> &'static str {
        match self {
            Kind::Denied => "fault-denied-brief",
            Kind::ReadOnly => "fault-read-only-brief",
            Kind::NoSpace => "fault-no-space-brief",
            Kind::NoSpaceToReplace => "fault-no-space-replace-brief",
            Kind::TooLarge => "fault-too-large-brief",
            Kind::NotFound => "fault-not-found-brief",
            Kind::Exists => "fault-exists-brief",
            Kind::InUse => "fault-in-use-brief",
            Kind::BadName => "fault-bad-name-brief",
            Kind::Unplugged => "fault-unplugged-brief",
            Kind::TrashLink => "fault-trash-link-brief",
            Kind::Phone(id) => id,
        }
    }

    fn of_io(kind: ErrorKind) -> Option<Kind> {
        Some(match kind {
            ErrorKind::PermissionDenied => Kind::Denied,
            ErrorKind::ReadOnlyFilesystem => Kind::ReadOnly,
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Kind::NoSpace,
            ErrorKind::FileTooLarge => Kind::TooLarge,
            ErrorKind::NotFound => Kind::NotFound,
            ErrorKind::AlreadyExists => Kind::Exists,
            ErrorKind::ResourceBusy | ErrorKind::ExecutableFileBusy => Kind::InUse,
            ErrorKind::InvalidFilename => Kind::BadName,
            _ => return None,
        })
    }

    /// The kind an OpenDAL error starts with ("PermissionDenied (permanent) at write…").
    fn of_dal(text: &str) -> Option<Kind> {
        let (word, rest) = text.split_once(' ')?;
        if !rest.starts_with('(') {
            return None;
        }
        Some(match word {
            "PermissionDenied" => Kind::Denied,
            "NotFound" => Kind::NotFound,
            "AlreadyExists" => Kind::Exists,
            _ => return None,
        })
    }
}

/// The kind of a raw error text and the file it names, when there is one. The code of the
/// system ("(os error 28)") comes first: OpenDAL calls "Unexpected" a full disk or a read-only
/// one. The code is read on the system that gave it, so Windows' codes are Windows' own.
/// A full disk while writing the hidden files of a replace (`source::save_names`) says why a
/// file that fits on the disk did not (#90).
pub(crate) fn recognise(text: &str) -> Option<(Kind, Option<String>)> {
    if let Some(id) = crate::mtp::in_words(text) {
        return Some((Kind::Phone(id), None));
    }
    let gone = text.contains(crate::stick::GONE).then_some(Kind::Unplugged);
    let link = || text.contains(crate::trash::system::BIN_IS_LINK).then_some(Kind::TrashLink);
    let mut kind = gone.or_else(link).or_else(|| os_code(text).and_then(of_code)).or_else(|| of_hresult(text)).or_else(|| Kind::of_dal(text))?;
    // OpenDAL names its service: the disk of a server is not one of this computer.
    if kind == Kind::Unplugged && text.split_once("service: ").is_some_and(|(_, service)| service.split([',', ' ']).next() != Some("fs")) {
        return None;
    }
    let path = context_path(text);
    let own = path.as_deref().map(source::name).unwrap_or_default();
    if kind == Kind::NoSpace && source::leftover(own) {
        kind = Kind::NoSpaceToReplace;
    }
    Some((kind, Some(source::saved_image(own).to_string()).filter(|n| !n.is_empty())))
}

/// Whether the text `e` of an error, FFmpeg's last lines too, says that a disk is full.
pub(crate) fn no_space(e: &str) -> bool {
    let full = recognise(e).is_some_and(|(kind, _)| matches!(kind, Kind::NoSpace | Kind::NoSpaceToReplace));
    full || e.lines().any(crate::ffmpeg::disk_full)
}

/// The kind of a system's error code. Windows says that a file is held by another program with
/// codes Rust leaves uncategorized: ERROR_SHARING_VIOLATION (32), ERROR_LOCK_VIOLATION (33), and
/// ERROR_UNABLE_TO_REMOVE_REPLACED (1175) from the `ReplaceFileW` of a paste over a file (#90).
fn of_code(code: i32) -> Option<Kind> {
    if cfg!(windows) && matches!(code, 32 | 33 | 1175) {
        return Some(Kind::InUse);
    }
    if disk_gone(cfg!(windows), code) {
        return Some(Kind::Unplugged);
    }
    Kind::of_io(std::io::Error::from_raw_os_error(code).kind())
}

/// Whether the system's error code `code` (`windows`: Windows', whose codes are other) says that the
/// disk is no longer there (Piero, 27/12): on Windows, by winerror.h, ERROR_NO_SUCH_DEVICE (433, a
/// stick pulled out while a video was written on it, Windows 11, 27/12), ERROR_DEVICE_NOT_CONNECTED
/// (1167) and ERROR_DEVICE_REMOVED (1617); on Linux ENODEV (19), which the kernel gives for a disk
/// that is offline (BLK_STS_OFFLINE). Not the codes that may be something else, left as they were:
/// a disk failing (EIO, looked into where the file is written, `stick::told`; ERROR_GEN_FAILURE, 31;
/// ERROR_IO_DEVICE, 1117), a named pipe or a socket (ENXIO), a drive without its disk (ENOMEDIUM;
/// ERROR_NOT_READY, 21; ERROR_NO_MEDIA_IN_DRIVE, 1112), a disk written by others
/// (ERROR_FILE_INVALID, 1006), a share (55): on Windows `stick::root_gone` looks into them.
pub(crate) fn disk_gone(windows: bool, code: i32) -> bool {
    if windows { matches!(code, 433 | 1167 | 1617) } else { code == 19 }
}

/// Whether an error of a deletion says that the item is not there any more (deleted or moved by
/// another program meanwhile): the grid had it still (#207).
pub(crate) fn gone(detail: &str) -> bool {
    matches!(recognise(detail), Some((Kind::NotFound, _)))
}

/// Whether an error of a file of a share of the network says the share is out of reach, by the
/// code of the system (`windows`: Windows', whose codes are other): on Windows ERROR_BAD_NETPATH
/// (53), which io calls "not found", from a NAS switched off (Windows 11, 9/12); on Linux the network
/// down or no route to the computer (ENETDOWN, ENETUNREACH, EHOSTDOWN, EHOSTUNREACH), and EIO,
/// which gvfs gives for a file of a NAS switched off (P93, 10/12); the callers ask it only of a
/// share of the network, where EIO is not a disk failing.
/// On Windows also, the network gone (P96W, 10/12 evening, Piero's go on the codes): an
/// unexpected network error (59), the network name no longer there (64) or not found (67), the
/// network location out of reach (1231). Also as the `trash` crate gives them on Windows, as
/// HRESULTs (0x80070035 for 53, `of_hresult`).
pub(crate) fn unreached(windows: bool, detail: &str) -> bool {
    const WINDOWS: [i32; 5] = [53, 59, 64, 67, 1231];
    let codes: &[i32] = if windows { &WINDOWS } else { &[5, 100, 101, 112, 113] };
    os_code(detail).is_some_and(|c| codes.contains(&c)) || (windows && WINDOWS.iter().any(|c| detail.contains(&format!("(0x{:08X})", 0x8007_0000u32 | *c as u32))))
}

/// The keys that can follow the path in the context of an OpenDAL error (0.59.5: `error_context.rs`,
/// `Error::with_operation`, and the service's own when it named the path first).
const AFTER_PATH: [&str; 16] =
    ["accepted", "called", "copied", "deleted", "from", "listed", "processed", "range", "read", "service", "service_operation", "size", "source", "to", "version", "written"];

/// The path of an OpenDAL error's context: "context: { service: fs, path: a/b, c.jpg, size: 1 }".
/// It ends at the next key OpenDAL writes after a path (`AFTER_PATH`), or where the context does
/// (" } => "): a name with ", word: " or " }" in it stays whole (audit 0.80.0 N57.4).
fn context_path(text: &str) -> Option<String> {
    let (_, after) = text.split_once("context: { ")?;
    let start = if after.starts_with("path: ") { 6 } else { after.find(", path: ")? + 8 };
    let after = &after[start..];
    let context = &after[..after.find(" } => ").or_else(|| after.find(" }")).unwrap_or(after.len())];
    let end = context.match_indices(", ").find(|(i, _)| context[i + 2..].split_once(": ").is_some_and(|(key, _)| AFTER_PATH.contains(&key)));
    let path = context[..end.map_or(context.len(), |(i, _)| i)].trim();
    (!path.is_empty()).then(|| path.to_string())
}

/// Ids whose sentence only wraps the detail: a recognised detail takes their place. With the
/// others ("the original could not be moved to the trash: …") the plain sentence becomes the detail.
const WRAPPERS: [&str; 5] = ["error-detail", NOT_FOUND, "error-path", "error-permission", "error-exists"];

/// Ids whose detail is a name or an address, part of the sentence: never put apart as a detail.
const NAMED: [&str; 11] = [
    "error-path",
    source::ADDRESS_MISSING,
    source::NETWORK_UNREACHED,
    NOT_FOUND,
    "error-exists",
    "error-paste-inside",
    "error-too-deep",
    "error-unsupported",
    "error-no-host",
    crate::model_gltf::MISSING_BIN,
    crate::model_gltf::OUTSIDE_BIN,
];

/// Ids with a sentence of a few words (`<id>-brief`), for the lists of the messages (`I18n::brief`).
const BRIEF: [&str; 8] = [
    crate::model_gltf::MISSING_BIN,
    crate::model_gltf::OUTSIDE_BIN,
    crate::model_gltf::DAMAGED_INSIDE,
    crate::model_gltf::INCOMPLETE,
    crate::model_gltf::CUT,
    crate::model_gltf::CUT_SIZES,
    SERVER_CUT,
    crate::mtp::UNEXPLAINED,
];

/// Ids whose sentence says all the user can act on (Fable's reading of the texts, 7/12): the
/// text the phone, the server, the trash or the system gave, in English, is not shown under it
/// any more but goes to the log (`log_said`); under the sentence only why said in the user's
/// language, when it can be (`I18n::said_plainly`).
const ALONE: [&str; 20] = [
    "error-phone-disconnected",
    "error-phone-timeout",
    "error-phone-name-taken",
    "error-no-device",
    "error-not-ready",
    "error-no-storage",
    "error-no-device-once",
    "error-not-ready-once",
    "error-no-storage-once",
    "error-device-kde",
    "error-device-kde-back",
    "error-use-mount",
    "error-device-busy-once",
    "error-use-mount-once",
    "error-no-sftp",
    "error-trash-failed",
    // The PDF engine's own words and ours about it (INGMOT, #396).
    "pdf-engine-failed",
    "pdf-error-read",
    // The OCR engine's, in English (`ocr_engine`).
    "ocr-engine-failed",
    // How many bytes (`ocr_job`).
    "ocr-no-memory",
];

/// The id that says the error `id` where nothing tries again by itself (a paste, a save that failed,
/// `kept.rs`): a phone not there without "EyeCanSee retries by itself every 2 seconds", which only the
/// folder open does; one held by another program, or not opened directly, without F5 or the button
/// that releases it, which only the grid has (D433).
pub(crate) fn tried_once(id: &str) -> &str {
    match id {
        "error-no-device" => "error-no-device-once",
        "error-not-ready" => "error-not-ready-once",
        "error-no-storage" => "error-no-storage-once",
        "error-device-busy" | "error-device-kde" | "error-device-kde-back" => "error-device-busy-once",
        "error-use-mount" => "error-use-mount-once",
        id => id,
    }
}

/// Whether `I18n::error` says the error as a file or a folder that is not there.
pub(crate) fn said_not_there((id, detail): &source::Error) -> bool {
    match recognise(detail) {
        Some((kind, _)) => kind == Kind::NotFound && WRAPPERS.contains(id),
        None => *id == NOT_FOUND,
    }
}

/// The raw detail of an error (`how` it is said), in the log: once while it is among the last ones, as
/// a window draws its errors at every frame (audit 30/12 N01.2).
fn log_said(id: &str, how: impl std::fmt::Display, detail: &str) {
    static LAST: std::sync::Mutex<std::collections::VecDeque<String>> = std::sync::Mutex::new(std::collections::VecDeque::new());
    if crate::logging::log_enabled() {
        let line = format!("error {id}, said {how}: {detail}");
        if new_line(&mut LAST.lock().unwrap_or_else(|e| e.into_inner()), &line) {
            log!("{line}");
        }
    }
}

/// Whether `line` is none of the `last` eight, which it joins.
fn new_line(last: &mut std::collections::VecDeque<String>, line: &str) -> bool {
    if last.iter().any(|l| l == line) {
        return false;
    }
    last.truncate(7);
    last.push_front(line.to_string());
    true
}

/// `said`, the text of an error as it is shown, and `raw`, its detail: when nothing better than
/// the raw text could be said, the raw text in brackets, as the detail (`kept`: as it is kept in
/// the text, `md` in a message window). For a sentence that ends where the error starts on a
/// line of its own (`save-failed`, `kept-failed-phone`).
pub(crate) fn apart(said: String, raw: &str, kept: &str) -> String {
    let raw = raw.trim();
    if said.trim() != kept.trim() || raw.is_empty() || raw.starts_with('(') || raw.contains('\n') {
        return said;
    }
    format!("({})", kept.trim())
}

/// A sentence and, apart, a library's text: the text under the sentence as its detail, in
/// brackets on a line of its own (`error_bar::with_detail`); as it is when it has more lines or
/// its own brackets.
fn under((sentence, apart): (String, Option<String>)) -> String {
    match apart {
        Some(raw) if !raw.contains('\n') && !raw.starts_with('(') => format!("{sentence}\n({raw})"),
        Some(raw) => format!("{sentence}\n{raw}"),
        None => sentence,
    }
}

impl I18n {
    /// An error that travelled as text, as the user reads it: ours (`said`) in their language,
    /// a phone's too (`mtp::in_words`), any other text as it is.
    pub(crate) fn told(&self, e: &str) -> String {
        let (id, value) = e.split_once('\u{1}').unwrap_or((e, ""));
        let Some(&(_, key)) = TOLD.iter().find(|(k, _)| *k == id) else { return crate::mtp::in_words(e).map_or_else(|| e.to_string(), |id| self.t(id)) };
        match key {
            "" => self.t(id),
            "size" => self.t_args(id, &[(key, &value.parse().map_or_else(|_| value.to_string(), |n| crate::human::size(self, n)))]),
            _ => self.t_args(id, &[(key, value)]),
        }
    }

    /// An error that travelled as text, when it can be said in the user's language: ours
    /// (`told`), or a refusal of the system in brief (`recognise`); `None` for a library's or the
    /// system's other words, never shown (Piero, 7/12). Nothing logged: called at every frame.
    pub(crate) fn told_known(&self, e: &str) -> Option<String> {
        let said = self.told(e);
        if said != e {
            return Some(said);
        }
        recognise(e).map(|(kind, _)| self.t(kind.brief_id()))
    }

    /// The sentence `id` with the error `e` (`told_known`) as its detail, or the sentence `other`
    /// alone when it cannot be said: never the English of a library under it (`convert-error`,
    /// Piero 7/12, 17:42). The raw text is in the log, written where the error was made.
    pub(crate) fn told_plainly(&self, id: &str, e: &str, other: &str) -> String {
        self.told_known(e).map_or_else(|| self.t(other), |said| self.t_args(id, &[("detail", &said)]))
    }

    /// `told_plainly`, with the text kept when it cannot be said: the sentence `other`, and under
    /// it in brackets the text as it came, on one line, as the detail (`error_bar::bar_parts`
    /// draws it smaller and fainter): with the log off it was lost (Piero, 15/12 evening, E15.2:
    /// print and Copy image).
    pub(crate) fn told_plainly_under(&self, id: &str, e: &str, other: &str) -> String {
        if let Some(said) = self.told_known(e) {
            return self.t_args(id, &[("detail", &said)]);
        }
        let raw = e.split_whitespace().collect::<Vec<_>>().join(" ");
        if raw.is_empty() { self.t(other) } else { format!("{}\n({raw})", self.t(other)) }
    }

    /// The sentence `id` with the error `e` that travelled as text: ours (`told`) in the sentence,
    /// the system's own text under it as the detail (`error_bar::with_detail`).
    pub(crate) fn told_in(&self, id: &str, e: &str) -> String {
        let said = self.told(e);
        let text = self.t_args(id, &[("detail", &said)]);
        if said == e { crate::error_bar::with_detail(&text, e) } else { text }
    }

    /// The text of an error, said plainly when its detail is recognised (`recognise`); its raw
    /// text goes to the log.
    pub(crate) fn error(&self, id: &str, detail: &str) -> String {
        if ALONE.contains(&id) {
            return self.alone(id, detail, false);
        }
        // A GLB cut short, with the two sizes written as the program writes them (#178).
        if let Some(text) = crate::model_gltf::cut_text(self, id, detail) {
            return text;
        }
        // A model with more triangles than its format's cap, said with the cap (D1).
        if let Some(text) = crate::model_limit::said(self, id, detail, false) {
            return text;
        }
        // The CAD engine stopped for its time or its memory (#175).
        if let Some(text) = crate::occt_engine::said(self, id, detail, false) {
            return text;
        }
        if let Some((name, raw)) = detail.split_once('\u{1}').filter(|_| id == NOT_OPENED) {
            return self.not_opened(name, raw).0;
        }
        if let Some(kind) = foreseen(id) {
            return self.fault(kind, Some(detail));
        }
        // What stopped a deletion on FTP, with its name (NOMSP).
        if let Some(text) = crate::ftp::stopped::said(self, id, detail, false) {
            return text;
        }
        // A PSD saved over itself without ImageMagick (#389): said, not as the library's text.
        if detail == crate::decode::MAGICK_MISSING {
            let plain = self.t("magick-missing");
            return if WRAPPERS.contains(&id) { plain } else { self.t_plain(id, &[("detail", &plain)]) };
        }
        // What a drawing would lose in the other format, in the user's language (#340).
        if id == crate::batch::SKIP_WOULD_LOSE {
            return self.t_args(id, &[("detail", &crate::cad_convert::said(self, detail))]);
        }
        if let Some(text) = with_size(self, id, detail, false).or_else(|| with_path(self, id, detail, false)) {
            return text;
        }
        if let Some(text) = failed_told(self, id, detail) {
            return text;
        }
        if let Some((name, raw)) = detail.split_once('\u{1}').filter(|_| with_name(id)) {
            let text = self.t_plain(id, &[("name", name)]);
            let raw = self.why_under(id, raw);
            return if raw.is_empty() { text } else { format!("{text}\n({raw})") };
        }
        // A detail sent with its own id (`id\u{1}detail`): a picture too large (`pixel_limit`).
        if let Some((inner, d)) = detail.split_once('\u{1}').filter(|(i, _)| crate::pixel_limit::is_too_large(i)) {
            let plain = self.t_args(inner, &[("detail", d)]);
            return if WRAPPERS.contains(&id) { plain } else { self.t_plain(id, &[("detail", &plain)]) };
        }
        // Not recognised: the library's text under the sentence, in brackets, as the detail
        // (`error_bar::with_detail`); not a name or an address, which belongs in the sentence.
        let Some((kind, name)) = recognise(detail) else {
            let text = self.t_plain(id, &[("detail", detail)]);
            return if NAMED.contains(&id) { text } else { crate::error_bar::with_detail(&text, detail) };
        };
        log_said(id, format_args!("as {kind:?}"), detail);
        let plain = self.fault(kind, name.as_deref());
        if WRAPPERS.contains(&id) { plain } else { self.t_plain(id, &[("detail", &plain)]) }
    }

    /// The error of the deletion of `path`: `error`, but an error of the trash that nothing says is, after
    /// the name, "unexpected error" as for a file of a job (D458, `trash_unsaid`). Not `error-trash-failed`, which calls
    /// the file the original: it may be a copy, or a sidecar whose photo went. The caller logs the text.
    pub(crate) fn deletion_failed(&self, path: &str, id: &str, detail: &str) -> String {
        let why = match recognise(detail) {
            Some((kind @ Kind::TrashLink, _)) => kind.brief_id(),
            _ if trash_unsaid(detail) => JOB_FAILED_OTHER,
            _ => return self.error(id, detail),
        };
        format!("{}: {}", source::shown(path), self.t(why))
    }

    /// Why an item was not undone, after its name: in words when it can be said, as Windows says it of its
    /// Recycle Bin (`trash_unsaid`), otherwise "unexpected error" (D459). The text is in the log.
    pub(crate) fn undo_failed(&self, e: &str) -> String {
        let bin = e.starts_with("Error during a `trash` operation: ") && !trash_unsaid(e);
        self.told_known(e).unwrap_or_else(|| if bin { e.to_string() } else { self.t(JOB_FAILED_OTHER) })
    }

    /// The text `raw` under the sentence of `with_name`: why the trash refused a file (`REPLACED_TRASH`)
    /// in the user's language when it can be said (D458), as the others came.
    /// Nothing for an error of the trash that nothing says: the sentence is enough, the text is in the log.
    pub(crate) fn why_under(&self, id: &str, raw: &str) -> String {
        if id == REPLACED_TRASH && trash_unsaid(raw) {
            return String::new();
        }
        let said = if id == REPLACED_TRASH { self.told_known(raw) } else { None };
        said.unwrap_or_else(|| raw.to_string())
    }

    /// A failed load as shown. The fixed sentences the grid recognises (`occt::MISSING`) stay
    /// untranslated where they are kept and are translated here (#102).
    /// An error sent with its Fluent id (`id\u{1}detail`: a picture too large, `pixel_limit`) is
    /// translated too, and ours of `TOLD` kept as a bare id (`mpv::CANNOT_PLAY`: the slideshow
    /// compares it).
    pub(crate) fn load_error(&self, e: &str) -> String {
        match e.split_once('\u{1}') {
            _ if e.contains(crate::stick::GONE) => self.fault(Kind::Unplugged, None),
            _ if e == crate::occt::MISSING => self.t("cad-engine-missing"),
            _ if e == crate::decode::MAGICK_MISSING => self.t("magick-missing"),
            Some((id, detail)) => self.error(id, detail),
            None => self.told(e),
        }
    }

    /// "Cannot open x": why said plainly under it when it is known, otherwise the library's text
    /// as the detail, in brackets on its own line, as `error_bar::with_detail` puts it.
    pub(crate) fn cannot_load(&self, file: &str, e: &str) -> String {
        under(self.cannot_load_apart(file, e))
    }

    /// Why two drawings were not compared (`e`: the name of the one that did not open and the
    /// text of its library, `name\u{1}raw`, or what else went wrong), for the error bar: the
    /// drawing said as the viewer says a file that does not open ("…: broken.dwg: Unsupported CAD
    /// version: "This"", R13 of 2026-11-21). Without the library's text, which the log has
    /// (`on_compared`): never English under the sentence (Piero, 7/12, 17:42); anything else is
    /// the sentence alone.
    pub(crate) fn compare_failed(&self, e: &str) -> String {
        let why = e.split_once('\u{1}').map(|(name, raw)| self.not_opened(name, raw).0).unwrap_or_default();
        self.t_args("compare-failed", &[("error", &why)]).trim_end().to_string()
    }

    /// `cannot_load` in two parts: the sentence, with why said plainly under it when it is
    /// known, and apart the library's text when it is not.
    fn cannot_load_apart(&self, file: &str, e: &str) -> (String, Option<String>) {
        let said = self.load_error(e);
        if said != e {
            return (self.t_args("cannot-load", &[("file", file), ("error", &said)]), None);
        }
        let sentence = self.t_args("cannot-load", &[("file", file), ("error", "")]).trim_end().to_string();
        // A library that fell on the file: tokio's words ("task 7 panicked with message …") are for the log (D534).
        if e.starts_with("task ") && e.contains(" panicked") {
            log_said(NOT_OPENED, "without its detail", e);
            return (sentence, None);
        }
        (sentence, Some(e.trim().to_string()).filter(|raw| !raw.is_empty()))
    }

    /// The file `name` that could not be decoded, with the library's text `raw` (`NOT_OPENED`):
    /// the viewer's sentence (`cannot_load_apart`, "Cannot open x"), and apart the library's text, for
    /// Copy and the log ("Error: No decoder found, model '', …" said nothing to the user, 21/11).
    /// A reason the system gave (no permission, a full disk) is said plainly, as everywhere.
    pub(crate) fn not_opened(&self, name: &str, raw: &str) -> (String, Option<String>) {
        if let Some((kind, file)) = recognise(raw) {
            log_said(NOT_OPENED, format_args!("as {kind:?}"), raw);
            return (self.fault(kind, Some(file.as_deref().unwrap_or(name))), None);
        }
        self.cannot_load_apart(name, raw)
    }

    /// Why, in a few words, to go after a file's name in a list of a message (`notice_list`: "a.gltf:
    /// the file a.bin is missing"), for the errors that have such words (`BRIEF`) and for what
    /// the system said (`recognise`). `None`: the list has the name alone, Copy the whole text.
    pub(crate) fn brief(&self, id: &str, detail: &str) -> Option<String> {
        if BRIEF.contains(&id) {
            return Some(self.t_args(&format!("{id}-brief"), &[("detail", detail)]));
        }
        if detail == crate::decode::MAGICK_MISSING {
            return Some(self.t("magick-missing-brief"));
        }
        if let Some(kind) = foreseen(id) {
            return Some(self.t(kind.brief_id()));
        }
        if let Some(text) = crate::model_limit::said(self, id, detail, true).or_else(|| crate::occt_engine::said(self, id, detail, true)) {
            return Some(text);
        }
        recognise(detail).map(|(kind, _)| self.t(kind.brief_id()))
    }

    /// `brief`, of a failed load as the loader gives it (`load_error`).
    pub(crate) fn brief_load(&self, e: &str) -> Option<String> {
        match e.split_once('\u{1}') {
            _ if e == crate::occt::MISSING => Some(self.t("cad-engine-missing-brief")),
            _ if e == crate::decode::MAGICK_MISSING => Some(self.t("magick-missing-brief")),
            Some((id, detail)) => self.brief(id, detail),
            None => self.brief("", e),
        }
    }

    /// `error`, to go in a message window's Markdown (`save_dialogs::notice_text`): the same
    /// words (`plain` of it is `error`), with the name, the folder or the server in bold where the
    /// message has it so (Piero, 28/11), and the detail protected.
    pub(crate) fn error_md(&self, id: &str, detail: &str) -> String {
        if ALONE.contains(&id) {
            return self.alone(id, detail, true);
        }
        if foreseen(id).is_some() {
            return self.t_args(id, &[("known", "yes"), ("name", &md(detail))]);
        }
        if let Some(text) = crate::ftp::stopped::said(self, id, detail, true) {
            return text;
        }
        if let Some(text) = with_size(self, id, detail, true).or_else(|| with_path(self, id, detail, true)) {
            return text;
        }
        if let Some((name, raw)) = detail.split_once('\u{1}').filter(|_| with_name(id)) {
            let text = self.t_args(id, &[("name", &md(name))]);
            let raw = self.why_under(id, raw);
            return if raw.is_empty() { text } else { format!("{text}\n({})", md(&raw)) };
        }
        let special = detail.contains('\u{1}') || detail == crate::decode::MAGICK_MISSING || id == crate::model_gltf::CUT_SIZES || crate::model_limit::is_said(id) || crate::occt_engine::is_said(id) || id == crate::batch::SKIP_WOULD_LOSE || crate::model_gltf::cut_text(self, id, detail).is_some();
        if special {
            return md(&self.error(id, detail));
        }
        let Some((kind, name)) = recognise(detail) else {
            let text = self.t_args(id, &[("detail", &md(detail))]);
            return if NAMED.contains(&id) { text } else { detail_under_md(text, detail) };
        };
        log_said(id, format_args!("as {kind:?}"), detail);
        let known = if name.is_some() { "yes" } else { "no" };
        let said = self.t_args(kind.id(), &[("known", known), ("name", &md(name.as_deref().unwrap_or_default()))]);
        if WRAPPERS.contains(&id) { said } else { self.t_args(id, &[("detail", &said)]) }
    }

    /// "Cannot save.", with the error said plainly under it; a text not recognised in brackets,
    /// as the detail (it was in the sentence: "Cannot save: timeout", Fable 7/12).
    pub(crate) fn save_failed(&self, (id, detail): &source::Error) -> String {
        self.t_args("save-failed", &[("detail", &apart(self.error(id, detail), detail, detail))])
    }

    /// `error_md`, for a message where the error stands on a line of its own (`kept-failed-phone`):
    /// a text not recognised in brackets, as the detail.
    pub(crate) fn error_md_apart(&self, id: &str, detail: &str) -> String {
        apart(self.error_md(id, detail), detail, &md(detail.trim()))
    }

    /// An error that travelled as text, to go inside a sentence's brackets (`edit-pick-failed`): ours in the user's language (`told`), what the system said in a few
    /// words (`recognise`: "Permission denied (os error 13)" was shown as it is, Fable 7/12); any
    /// other text as it is.
    pub(crate) fn told_inside(&self, id: &str, e: &str) -> String {
        self.t_args(id, &[("detail", &self.told_brief(e))])
    }

    /// `told_inside`'s words for `e`: ours, the system's in brief, or the text as it is.
    fn told_brief(&self, e: &str) -> String {
        let said = self.told(e);
        match recognise(e) {
            Some((kind, _)) if said == e => self.t(kind.brief_id()),
            _ => said,
        }
    }

    /// The sentence `id` on a line of its own (`srv-save-failed`: bold whole in the bar), and why
    /// on the line under it: ours that are sentences of their own (`OWN_LINE`) as they are, in
    /// plain text; anything else in brackets, as the detail (`told_brief`). In brackets inside
    /// the sentence, the bold stopped at the colon of "…are locked: unlock them…" (Piero, 7/12,
    /// P26R).
    pub(crate) fn told_under(&self, id: &str, e: &str) -> String {
        let ours = e.split_once('\u{1}').is_some_and(|(k, _)| OWN_LINE.contains(&k));
        let why = if ours { self.told(e) } else { format!("({})", self.told_brief(e)) };
        self.t_args(id, &[("detail", &why)])
    }

    /// Why an error happened, in the user's language when it can be: ours (`TOLD`) or what the
    /// system said (`recognise`); `None` for any other text. `bold`: for a message window.
    fn said_plainly(&self, detail: &str, bold: bool) -> Option<String> {
        let said = self.told(detail);
        if said != detail {
            return Some(said);
        }
        let (kind, name) = recognise(detail)?;
        Some(match bold {
            true => self.t_args(kind.id(), &[("known", if name.is_some() { "yes" } else { "no" }), ("name", &md(name.as_deref().unwrap_or_default()))]),
            false => self.fault(kind, name.as_deref()),
        })
    }

    /// An error of `ALONE`: its sentence, and under it in brackets why, when it can be said
    /// plainly; the raw detail to the log.
    fn alone(&self, id: &str, detail: &str, bold: bool) -> String {
        log_said(id, "without its detail", detail);
        let text = if bold { self.t(id) } else { self.t_plain(id, &[]) };
        // Not the phone's own words again: the sentence says them, or they add nothing to it.
        match self.said_plainly(detail, bold).filter(|_| crate::mtp::in_words(detail).is_none()) {
            Some(why) => format!("{text}\n({why})"),
            None => text,
        }
    }

    /// The sentence of `kind`, with the file's name when it is known.
    pub(crate) fn fault(&self, kind: Kind, name: Option<&str>) -> String {
        self.t_plain(kind.id(), &[("known", if name.is_some() { "yes" } else { "no" }), ("name", name.unwrap_or_default())])
    }
}

/// `error_bar::with_detail` for `error_md`: the library's text `raw` at the end of `text`
/// (Markdown, `raw` protected in it) put under it in brackets, as `error` puts it.
fn detail_under_md(text: String, raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() || raw.starts_with('(') || raw.contains('\n') {
        return text;
    }
    let kept = md(raw);
    match text.trim_end().strip_suffix(&kept).map(|head| head.trim_end().trim_end_matches(':').trim_end()) {
        Some(head) if !head.is_empty() => format!("{head}\n({kept})"),
        _ => text,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The save into a folder without write permission, as the user saw it (2026-11-10).
    const DENIED: &str = "PermissionDenied (permanent) at write, context: { service_operation: OpenForWrite, service: fs, path: tests/read-only/Orchid (modificata).jpg, size: 2392621, written: 0 } => permission denied, source: Permission denied (os error 13)";

    /// A full disk as the system says it, with its own code: Linux's ENOSPC (28); Windows'
    /// ERROR_DISK_FULL (112, `ErrorKind::StorageFull`), where 28 is ERROR_OUT_OF_PAPER.
    #[cfg(not(windows))]
    pub(in crate::fault) const FULL: &str = "No space left on device (os error 28)";
    #[cfg(windows)]
    pub(in crate::fault) const FULL: &str = "There is not enough space on the disk. (os error 112)";

    #[test]
    fn opendal_permission() {
        assert_eq!(recognise(DENIED), Some((Kind::Denied, Some("Orchid (modificata).jpg".into()))));
    }

    #[cfg(unix)]
    #[test]
    fn system_codes_first() {
        // OpenDAL calls a full disk and a read-only one "Unexpected": the system's code says which.
        let full = "Unexpected (temporary) at write, context: { service: fs, path: a/b.jpg } => no storage space, source: No space left on device (os error 28)";
        assert_eq!(recognise(full), Some((Kind::NoSpace, Some("b.jpg".into()))));
        // The new version written under its hidden name: the image's name is said (#90), and why.
        let hidden = full.replace("a/b.jpg", "a/.b.jpg.eyecansee-new");
        assert_eq!(recognise(&hidden), Some((Kind::NoSpaceToReplace, Some("b.jpg".into()))));
        // As the local replace words it (`replace::local::at`).
        let local = "write, context: { path: .b.jpg.eyecansee-new } => No space left on device (os error 28)";
        assert_eq!(recognise(local), Some((Kind::NoSpaceToReplace, Some("b.jpg".into()))));
        let ro = "Unexpected (temporary) at write, context: { path: c.png, service: fs } => read-only filesystem or storage medium, source: Read-only file system (os error 30)";
        assert_eq!(recognise(ro), Some((Kind::ReadOnly, Some("c.png".into()))));
        // A plain system error: the kind, no name.
        assert_eq!(recognise("Permission denied (os error 13)"), Some((Kind::Denied, None)));
        assert_eq!(recognise("File exists (os error 17)"), Some((Kind::Exists, None)));
        assert_eq!(recognise("File too large (os error 27)"), Some((Kind::TooLarge, None)));
    }

    /// A file held by another program, as Windows says it: opening it, or replacing it (#90).
    #[cfg(windows)]
    #[test]
    fn windows_in_use() {
        for code in [32, 33, 1175] {
            let t = format!("replace, context: {{ path: a.jpg }} => in use (os error {code})");
            assert_eq!(recognise(&t), Some((Kind::InUse, Some("a.jpg".into()))), "{code}");
        }
    }

    /// Piero, 27/12: a disk or a stick pulled out while it is written, by the code of the system: its
    /// sentence, in every place that shows an error, and never the code. The words around the code are
    /// in the language of the system. Made-up path.
    #[test]
    fn a_disk_unplugged_is_said_in_words() {
        let code = if cfg!(windows) { 433 } else { 19 };
        let dal = format!("Unexpected (temporary) at write, context: {{ service: fs, path: made-up/.video.mkv.eyecansee-new, size: 1048576, written: 3145728 }} => uncategorized error, source: made up (os error {code})");
        // As the replace of a file of this computer words it (`replace::local::at`).
        let local = format!("write, context: {{ path: .video.mkv.eyecansee-new }} => made up (os error {code})");
        // A stick pulled out on Linux: EIO, looked into where the file is written.
        let marked = format!("write, context: {{ path: .video.mkv.eyecansee-new }} => made up (os error 5){}", crate::stick::GONE);
        for (lang, said, brief, alone, cannot) in [
            ("en", "\"video.mkv\": the disk was disconnected.", "the disk was disconnected", "The disk was disconnected.", "Cannot save."),
            ("it", "\"video.mkv\": il disco è stato scollegato.", "il disco è stato scollegato", "Il disco è stato scollegato.", "Impossibile salvare."),
        ] {
            let i18n = I18n::new(lang);
            for raw in [&dal, &local, &marked] {
                assert_eq!(recognise(raw), Some((Kind::Unplugged, Some("video.mkv".into()))));
                assert_eq!(i18n.error("error-detail", raw), said, "{lang}");
                assert_eq!(crate::save_dialogs::plain(&i18n.error_md("error-detail", raw)), said, "{lang}");
                assert_eq!(i18n.save_failed(&("error-detail", raw.clone())), format!("{cannot}\n{said}"), "{lang}");
                assert_eq!(i18n.brief("error-detail", raw).as_deref(), Some(brief), "{lang}");
                // A file of a job, and a video turned: its name and a few words, as any other reason.
                let ((id, detail), said) = (job_failed("video.mkv", raw), format!("video.mkv: {brief}"));
                assert_eq!((i18n.error(id, &detail), i18n.error_md(id, &detail)), (said.clone(), md(&said)), "{lang}");
            }
            assert_eq!(i18n.error("error-detail", &format!("made up (os error {code})")), alone, "{lang}");
        }
        // The disk still there: as before.
        #[cfg(unix)]
        assert_eq!(recognise(marked.strip_suffix(crate::stick::GONE).unwrap()), None);
        // A server's own disk, and a phone: as before.
        for service in ["sftp", "ftp", "webdav"] {
            assert_eq!(recognise(&dal.replace("service: fs", &format!("service: {service}"))), None, "{service}");
        }
        assert_eq!(recognise("device disconnected"), Some((Kind::Phone(crate::mtp::DISCONNECTED), None)));
    }

    /// Only the codes that say the disk is gone, each system its own; none of a share out of reach
    /// (`unreached`).
    #[test]
    fn codes_of_a_disk_unplugged() {
        let said = |windows| (0..=20_000).filter(|c| disk_gone(windows, *c)).collect::<Vec<_>>();
        assert_eq!((said(true), said(false)), (vec![433, 1167, 1617], vec![19]));
        for windows in [true, false] {
            assert!(said(windows).iter().all(|c| !super::unreached(windows, &format!("(os error {c})"))));
        }
        #[cfg(unix)]
        assert_eq!(libc::ENODEV, 19);
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::{ERROR_DEVICE_NOT_CONNECTED, ERROR_DEVICE_REMOVED, ERROR_NO_SUCH_DEVICE};
            assert_eq!([ERROR_NO_SUCH_DEVICE, ERROR_DEVICE_NOT_CONNECTED, ERROR_DEVICE_REMOVED], [433, 1167, 1617]);
        }
    }

    /// A full disk as Windows says it: ERROR_DISK_FULL (112) and ERROR_HANDLE_DISK_FULL (39), the
    /// two codes Rust calls `StorageFull`; 28 is ERROR_OUT_OF_PAPER there, not a full disk.
    #[cfg(windows)]
    #[test]
    fn windows_disk_full() {
        assert_eq!(recognise(FULL), Some((Kind::NoSpace, None)));
        // OpenDAL's words around it written as in `system_codes_first`, not seen on Windows.
        let full = "Unexpected (temporary) at write, context: { service: fs, path: a/b.jpg } => no storage space, source: There is not enough space on the disk. (os error 112)";
        assert_eq!(recognise(full), Some((Kind::NoSpace, Some("b.jpg".into()))));
        assert_eq!(recognise("write => (os error 39)"), Some((Kind::NoSpace, None)));
        assert_eq!(recognise("No space left on device (os error 28)"), None);
    }

    /// Compare drawings on a text file renamed `.dwg` (R13 of 2026-11-21): the bar says that the
    /// drawings were not compared, which one did not open and why, as the viewer says it; the
    /// library's English stays out, in the log only (Piero, 7/12, 17:42; `cad::not_read`). A drawing that is gone is said plainly; an error without a file, the
    /// sentence alone.
    #[test]
    fn drawings_not_compared() {
        let none: crate::model::Sibling = &|_| None;
        let Err(raw) = crate::cad::read_with(b"This is not a DWG drawing.\nA text file renamed for the test.\n", "broken.dwg", none) else { panic!("a text file read as a drawing") };
        for (lang, lead, open) in [("it", "Non è stato possibile confrontare i disegni", ["Impossibile aprire broken.dwg", "il file è rovinato o non si legge"]), ("en", "The drawings could not be compared", ["Cannot open broken.dwg", "the file is damaged or cannot be read"])] {
            let i18n = I18n::new(lang);
            let text = i18n.compare_failed(&format!("broken.dwg\u{1}{raw}"));
            assert_eq!(text, format!("{lead}\n{}", open.join("\n")));
            let p = crate::error_bar::bar_parts(&text);
            assert_eq!((p.lead, p.rest, p.lines, p.detail), (lead, "", open.to_vec(), Vec::<&str>::new()));
            assert_eq!(i18n.compare_failed("task 7 panicked"), lead);
        }
        let gone = "NotFound (permanent) at read, context: { service: fs, path: disegni/a.dxf } => entry not found";
        let it = I18n::new("it");
        assert_eq!(it.compare_failed(&format!("a.dxf\u{1}{gone}")), format!("Non è stato possibile confrontare i disegni\n{}", it.fault(Kind::NotFound, Some("a.dxf"))));
    }

    #[test]
    fn names_with_commas() {
        let t = "NotFound (permanent) at stat, context: { service: fs, path: Holidays, Rome/1, 2.jpg } => entry not found";
        assert_eq!(recognise(t), Some((Kind::NotFound, Some("1, 2.jpg".into()))));
        let t = "AlreadyExists (permanent) at rename, context: { path: x/a, b.jpg, to: y.jpg } => exists";
        assert_eq!(recognise(t), Some((Kind::Exists, Some("a, b.jpg".into()))));
    }

    /// Audit 0.80.0 N57.4: a name with ", word: " or " }" in it is said whole, not cut there: only
    /// what OpenDAL writes after the path ends it. Made-up names.
    #[test]
    fn names_that_look_like_the_context() {
        for name in ["foto, mare: 1.jpg", "a }b.jpg", "a } b, c: d.jpg"] {
            for rest in ["", ", size: 84, written: 0", ", range: 0-9, read: 0", ", to: y.jpg"] {
                let t = format!("NotFound (permanent) at stat, context: {{ service: fs, path: a/{name}{rest} }} => entry not found, source: x {{ y }} => z");
                assert_eq!(recognise(&t), Some((Kind::NotFound, Some(name.into()))), "{t}");
            }
        }
    }

    #[test]
    fn others_untouched() {
        assert_eq!(recognise("timeout"), None);
        assert_eq!(recognise("Unexpected (temporary) at read => connection reset"), None);
        assert_eq!(recognise("photos/a.jpg"), None);
        assert_eq!(recognise("NotFound here"), None);
    }

    /// A new file whose name the folder cannot hold (audit 2.4) is said as the system's own
    /// refusal of a name: in the error bar, in a summary's list and in a few words.
    #[cfg(unix)]
    #[test]
    fn a_name_not_written_said_as_the_systems_refusal() {
        // As the disk refuses a name too long (ENAMETOOLONG; ERROR_INVALID_NAME on Windows).
        let refused = "Unexpected (permanent) at write, context: { service: fs, path: out/Beach 12:30.png } => File name too long (os error 36)";
        assert_eq!(recognise(refused), Some((Kind::BadName, Some("Beach 12:30.png".into()))));
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            assert_eq!(i18n.error(NAME_NOT_HERE, "Beach 12:30.png"), i18n.error("error-detail", refused), "{lang}");
            assert_eq!(i18n.error_md(NAME_NOT_HERE, "Beach 12:30.png"), i18n.error_md("error-detail", refused), "{lang}");
            assert_eq!(i18n.brief(NAME_NOT_HERE, "Beach 12:30.png"), i18n.brief("error-detail", refused), "{lang}");
        }
    }

    /// A file too large for a FAT disk, told before the copy, is said as the system's own refusal
    /// after 4 GB (EFBIG; the codes of Windows are others).
    #[cfg(unix)]
    #[test]
    fn too_large_told_before_said_as_the_systems_refusal() {
        let refused = "Unexpected (permanent) at write, context: { service: fs, path: out/made up.mp4 } => File too large (os error 27)";
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            assert_eq!(i18n.error(TOO_LARGE_HERE, "made up.mp4"), i18n.error("error-detail", refused), "{lang}");
            assert_eq!(i18n.error_md(TOO_LARGE_HERE, "made up.mp4"), i18n.error_md("error-detail", refused), "{lang}");
            assert_eq!(i18n.brief(TOO_LARGE_HERE, "made up.mp4"), i18n.brief("error-detail", refused), "{lang}");
        }
    }

    #[test]
    fn sentences() {
        let i18n = I18n::new("en");
        let text = i18n.save_failed(&("error-detail", DENIED.into()));
        assert!(text.contains("\"Orchid (modificata).jpg\""), "{text}");
        assert!(!text.contains("PermissionDenied") && !text.contains("os error"), "{text}");
        // An id that only wraps the detail gives way; another keeps its sentence.
        assert_eq!(i18n.error(NOT_FOUND, DENIED), i18n.fault(Kind::Denied, Some("Orchid (modificata).jpg")));
        let trash = i18n.error("error-trash-failed", DENIED);
        assert!(trash.contains("trash") && trash.contains("Orchid") && !trash.contains("PermissionDenied"), "{trash}");
        // Not recognised: as before.
        assert_eq!(i18n.error("error-detail", "timeout"), "timeout");
        for kind in [Kind::Denied, Kind::ReadOnly, Kind::NoSpace, Kind::NoSpaceToReplace, Kind::TooLarge, Kind::NotFound, Kind::Exists, Kind::InUse, Kind::BadName, Kind::Unplugged] {
            for lang in ["en", "it"] {
                let i18n = I18n::new(lang);
                let (named, unnamed) = (i18n.fault(kind, Some("x.jpg")), i18n.fault(kind, None));
                assert!(named.contains("x.jpg") && !unnamed.contains("x.jpg") && named != unnamed, "{lang} {kind:?}");
            }
        }
    }

    /// A file a server stopped sending (L17 of 2026-11-21): a sentence with the name, the server's
    /// answer as the detail, in both languages; never "early eof".
    #[test]
    fn server_cut_said_plainly() {
        let detail = "self\u{1}550 Issue during transfer: read /prove/self: is a directory";
        let en = I18n::new("en").error(SERVER_CUT, detail);
        assert_eq!(en, "The server stopped sending \"self\" before the end.\n(550 Issue during transfer: read /prove/self: is a directory)");
        let it = I18n::new("it").error(SERVER_CUT, detail);
        assert!(it.starts_with("Il server ha smesso di inviare \"self\" prima della fine.\n("), "{it}");
        assert_eq!(I18n::new("en").error(SERVER_CUT, "a.jpg\u{1}"), "The server stopped sending \"a.jpg\" before the end.");
        assert!(!I18n::new("it").error_md(SERVER_CUT, detail).contains('\u{1}'));
    }

    /// #377: a file a paste would replace that the trash refused, said with its name (in bold in
    /// a message) and the system's words under it, in both languages.
    #[test]
    fn replaced_trash_said_with_the_name() {
        let detail = "x.jpg\u{1}Permission denied";
        let en = I18n::new("en").error(REPLACED_TRASH, detail);
        assert_eq!(en, "\"x.jpg\" was already there and could not be moved to the trash: it was not replaced and is unchanged.\n(Permission denied)");
        let it = I18n::new("it").error(REPLACED_TRASH, detail);
        assert!(it.starts_with("\"x.jpg\" c'era già e non si è potuto spostare nel cestino") && it.ends_with("\n(Permission denied)"), "{it}");
        let md_text = crate::save_dialogs::md;
        for lang in ["en", "it"] {
            let md = I18n::new(lang).error_md(REPLACED_TRASH, detail);
            assert!(md.starts_with(&format!("**\"{}\"**", md_text("x.jpg"))) && !md.contains('\u{1}'), "{md}");
        }
    }

    /// Convert…'s preview that could not be made (Piero, 7/12, 17:42): ours and a refusal of the
    /// system in the sentence, anything else the sentence of its own, never a library's English.
    #[test]
    fn convert_error_without_english() {
        let it = I18n::new("it");
        let shown = |e: &str| it.told_plainly("convert-error", e, "convert-error-other");
        assert_eq!(shown(&said(crate::heic_write::NO_FFMPEG, "")), "Impossibile convertire: Nessun FFmpeg su questo computer sa salvare in HEIC.");
        assert_eq!(shown(FULL), "Impossibile convertire: sul disco non c'è più spazio");
        assert_eq!(shown("VP8_ENC_ERROR_BAD_DIMENSION"), "Impossibile convertire l'immagine in questo formato.");
        assert_eq!(I18n::new("en").told_plainly("convert-error", "Format error encoding Tiff", "convert-error-other"), "The image cannot be converted to this format.");
    }

    #[test]
    fn engine_missing_translated() {
        assert_eq!(I18n::new("en").load_error(crate::occt::MISSING), "The CAD engine is missing.");
        assert_eq!(I18n::new("it").load_error(crate::occt::MISSING), "Manca il motore CAD.");
        assert_eq!(I18n::new("it").load_error("timeout"), "timeout");
        // A picture too large (`pixel_limit`), with its size.
        let e = crate::pixel_limit::check(60000, 60000).unwrap_err();
        assert_eq!(I18n::new("en").load_error(&e), "The image is too large: 60000 × 60000 pixels.\nEyeCanSee opens images of up to about 537 million pixels.");
        // Also as the detail of another error (a turn saved over the original, `replace::rewritten`).
        assert_eq!(I18n::new("en").error("error-detail", &e), I18n::new("en").load_error(&e));
        assert!(!I18n::new("it").error_md("batch-failed", &e).contains('\u{1}'));
    }

    /// Without ImageMagick (#389): the viewer's error, a job's list and Save of a PSD say it.
    #[test]
    fn magick_missing_translated() {
        let m = crate::decode::MAGICK_MISSING;
        assert_eq!(I18n::new("en").load_error(m), "The additional formats are missing.");
        assert_eq!(I18n::new("it").load_error(m), "Mancano i formati aggiuntivi.");
        assert_eq!(I18n::new("it").brief_load(m).as_deref(), Some("mancano i formati aggiuntivi"));
        let save = I18n::new("it").save_failed(&("error-detail", m.to_string()));
        assert!(save.contains("Mancano i formati aggiuntivi.") && !save.contains(m), "{save}");
        let (sentence, apart) = I18n::new("en").not_opened("a.xcf", m);
        assert!(sentence.contains("The additional formats are missing.") && apart.is_none(), "{sentence}");
        // In a message window (Markdown) and in its list, as a few words.
        assert_eq!(I18n::new("en").error_md("error-detail", m), md("The additional formats are missing."));
        assert_eq!(I18n::new("en").brief("error-detail", m).as_deref(), Some("the additional formats are missing"));
    }

    /// The message of a replace refused for want of room for the second copy (#90), in both
    /// languages: the reason, the name, what to do.
    #[cfg(unix)]
    #[test]
    fn no_space_to_replace() {
        let t = "write, context: { path: .f.jpg.eyecansee-new } => No space left on device (os error 28)";
        let en = I18n::new("en").error("error-detail", t);
        assert_eq!(en, "There is not enough space on the disk to replace \"f.jpg\": while it is being replaced, the disk needs room for a second copy of the file.\nFree some space and try again.");
        let it = I18n::new("it").error("error-detail", t);
        assert_eq!(it, "Sul disco non c'è abbastanza spazio per sostituire \"f.jpg\": durante la sostituzione serve spazio per una seconda copia del file.\nLibera un po' di spazio e riprova.");
        // A full disk while writing the file itself: the plain message.
        let plain = I18n::new("en").error("error-detail", &t.replace(".f.jpg.eyecansee-new", "f.jpg"));
        assert_eq!(plain, I18n::new("en").fault(Kind::NoSpace, Some("f.jpg")));
    }

    /// #432: the `trash` crate on Windows when the user said No to Windows' own question (a file
    /// too big for the Recycle Bin): COPYENGINE_E_USER_CANCELLED (0x80270000), and
    /// COPYENGINE_E_CANCELLED (0x80270001), also with more items failed; known by the code.
    #[test]
    fn windows_trash_cancelled() {
        let user = r#"Error during a `trash` operation: Os { code: -2144927744, description: "windows error: C:\\big.bin: the operation was cancelled (0x80270000)" }"#;
        let whole = r#"Error during a `trash` operation: Os { code: -2144927743, description: "windows error: C:\\big.bin: the operation was cancelled (0x80270001) (and 1 more item(s))" }"#;
        let hex_only = "windows error: D:\\big.bin: the operation was cancelled (0x80270000)";
        for t in [user, whole, hex_only] {
            assert!(cancelled(t), "{t}");
            assert!(!gone(t), "{t}");
        }
        let not_found = r#"Error during a `trash` operation: Os { code: -2147024894, description: "windows error: The system cannot find the file specified. (0x80070002)" }"#;
        let too_big = r#"Error during a `trash` operation: Os { code: -2144927689, description: "windows error: C:\\big.bin: x (0x80270037)" }"#;
        for t in [not_found, too_big, "Permission denied (os error 13)"] {
            assert!(!cancelled(t), "{t}");
        }
    }

    /// Audit 30/12 N26.3: a code in the name of the file, or in a server's answer, is not the error's: a
    /// deletion refused passed for one cancelled in Windows' question, and nothing was said; or for a file gone. Made-up names.
    #[test]
    fn a_code_in_a_name_is_not_the_error() {
        let dal = |name: &str, why: &str| format!("PermissionDenied (permanent) at delete, context: {{ service: sftp, path: {name} }} => {why}");
        for name in ["a (0x80270000).jpg", "a (0x80270001) } => b.jpg"] {
            for t in [dal(name, "made up"), format!("{name}: made up"), format!("made up: {name}"), name.to_string()] {
                assert!(!cancelled(&t), "{t}");
            }
        }
        for name in ["a (os error 2).jpg", "a (0x80070002).jpg", "a (os error 28) } => b.jpg"] {
            let t = dal(name, "made up");
            assert_eq!((os_code(&t), recognise(&t).map(|k| k.0)), (None, Some(Kind::Denied)), "{t}");
        }
        // The error's own code, after the name.
        let t = dal("a (os error 2).jpg", "made up (os error 13)");
        assert_eq!((os_code(&t), recognise(&t).map(|k| k.0)), (Some(13), Some(Kind::Denied)));
    }

    /// Audit 30/12 N01.2: a window draws its errors at every frame, and the log had a line for each frame; also
    /// with two on screen, one after the other.
    #[test]
    fn an_error_on_screen_is_logged_once() {
        let mut last = Default::default();
        let new: Vec<bool> = ["a", "b", "a", "b", "a"].map(|l| super::new_line(&mut last, l)).into();
        assert_eq!(new, [true, true, false, false, false]);
        // Eight others since: said again.
        assert!((0..8).all(|i| super::new_line(&mut last, &i.to_string())));
        assert!(super::new_line(&mut last, "a") && last.len() == 8);
    }

    /// Audit 30/12 C30b.d9 (D534): a library that falls on a damaged file is said with the sentence alone; what the
    /// runtime wrote of it, in English, is for the log.
    #[test]
    fn a_library_that_fell_is_said_without_its_words() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let fell = rt.block_on(rt.spawn_blocking::<_, ()>(|| panic!("made up"))).unwrap_err().to_string();
        assert!(fell.contains("panicked"), "{fell}");
        for (lang, said) in [("en", "Cannot open a.stl"), ("it", "Impossibile aprire a.stl")] {
            let i18n = I18n::new(lang);
            assert_eq!(i18n.cannot_load("a.stl", &fell), said);
            assert_eq!(i18n.not_opened("a.stl", &fell), (said.to_string(), None));
        }
        // Any other text stays as the detail.
        assert_eq!(I18n::new("en").cannot_load("a.stl", "made up"), "Cannot open a.stl\n(made up)");
    }

    /// #207: the `trash` crate on Windows, a folder deleted by another program: the error the
    /// user saw (Italian Windows), the same in English, and "path not found". Known by its code,
    /// which Windows does not translate; on any system, as the text says Windows' code.
    #[test]
    fn windows_trash_not_found() {
        let it = r#"Error during a `trash` operation: Os { code: -2147024894, description: "windows error: Impossibile trovare il file specificato. (0x80070002)" }"#;
        let en = r#"Error during a `trash` operation: Os { code: -2147024894, description: "windows error: The system cannot find the file specified. (0x80070002)" }"#;
        let path = r#"Error during a `trash` operation: Os { code: -2147024893, description: "windows error: Impossibile trovare il percorso specificato. (0x80070003)" }"#;
        for t in [it, en, path] {
            assert_eq!(recognise(t), Some((Kind::NotFound, None)), "{t}");
            for lang in ["en", "it"] {
                let i18n = I18n::new(lang);
                assert_eq!(i18n.error("error-detail", t), i18n.fault(Kind::NotFound, None), "{lang}: {t}");
            }
        }
        // Another error of Windows: as before.
        let other = r#"Error during a `trash` operation: Os { code: -2147467259, description: "windows error: Errore non specificato (0x80004005)" }"#;
        assert_eq!(recognise(other), None);
    }

    /// D458: the errors of the system as the `trash` crate gives them on Linux: the code is read on any
    /// system, and on Linux, whose codes they are, said with the sentences there were; so for a file that a
    /// paste would replace. The path is made up.
    #[test]
    fn linux_trash_said_in_words() {
        let cases = [(2, "NotFound", "No such file or directory", Kind::NotFound), (13, "PermissionDenied", "Permission denied", Kind::Denied), (28, "StorageFull", "No space left on device", Kind::NoSpace), (30, "ReadOnlyFilesystem", "Read-only file system", Kind::ReadOnly)];
        for (code, name, message, kind) in cases {
            let t = format!(r#"Error during a `trash` operation: FileSystem {{ path: "/made-up/a.jpg", source: Os {{ code: {code}, kind: {name}, message: "{message}" }} }}"#);
            assert_eq!((os_code(&t), cancelled(&t)), (Some(code), false), "{t}");
            #[cfg(target_os = "linux")]
            assert_eq!(::trash::Error::FileSystem { path: "/made-up/a.jpg".into(), source: std::io::Error::from_raw_os_error(code) }.to_string(), t);
            if cfg!(target_os = "linux") {
                assert_eq!(recognise(&t), Some((kind, None)), "{t}");
                for lang in ["en", "it"] {
                    let i18n = I18n::new(lang);
                    assert_eq!(i18n.error("error-detail", &t), i18n.fault(kind, None), "{lang}: {t}");
                    let replaced = i18n.error(REPLACED_TRASH, &format!("a.jpg\u{1}{t}"));
                    assert!(replaced.ends_with(&format!("\n({})", i18n.t(kind.brief_id()))), "{lang}: {replaced}");
                }
            }
        }
        // An HRESULT is not a code of the system.
        assert_eq!(os_code(r#"Os { code: -2147024894, description: "windows error: made up (0x80070002)" }"#), None);
    }

    /// The errors of the `trash` crate that have no sentence: without a code of the system, and with one
    /// that is not known. Made-up paths.
    pub(crate) fn trash_unsaid_texts() -> [String; 4] {
        let unknown = ::trash::Error::Unknown { description: "No mount points were found in \"/made-up\".".into() };
        let path = ::trash::Error::CanonicalizePath { original: "/made-up/a.jpg".into() };
        let unusable = r#"Error during a `trash` operation: FileSystem { path: "/made-up/a.jpg", source: Custom { kind: InvalidInput, error: "source must be below its mount point" } }"#;
        let code = r#"Error during a `trash` operation: FileSystem { path: "/made-up/a.jpg", source: Os { code: 20, kind: NotADirectory, message: "Not a directory" } }"#;
        [unknown.to_string(), path.to_string(), unusable.into(), code.into()]
    }

    /// The errors of the Recycle Bin whose HRESULT is not known, the words of Windows made up.
    pub(crate) fn trash_hresult_texts() -> [String; 2] {
        [(-2147024891, "0x80070005"), (-2147467259, "0x80004005")].map(|(code, hex)| format!(r#"Error during a `trash` operation: Os {{ code: {code}, description: "windows error: parole inventate ({hex})" }}"#))
    }

    /// D458 is of Linux: what Windows says of an HRESULT that is not known, in the user's language, is
    /// shown as before, after a deletion and under the sentence of a file that a paste would replace.
    #[test]
    fn an_unknown_hresult_is_shown_as_windows_says_it() {
        for raw in trash_hresult_texts() {
            for (lang, sentence) in [("en", "\"a.jpg\" was already there and could not be moved to the trash: it was not replaced and is unchanged."), ("it", "\"a.jpg\" c'era già e non si è potuto spostare nel cestino: non è stato sostituito ed è intatto.")] {
                let (i18n, detail) = (I18n::new(lang), format!("a.jpg\u{1}{raw}"));
                assert_eq!(i18n.deletion_failed("made-up/a.jpg", "error-detail", &raw), raw);
                assert_eq!(i18n.error(REPLACED_TRASH, &detail), format!("{sentence}\n({raw})"));
                assert_eq!(crate::save_dialogs::plain(&i18n.error_md(REPLACED_TRASH, &detail)), format!("{sentence}\n({raw})"));
            }
        }
    }

    /// D458: such an error is never shown as it came: after a deletion the name and
    /// "unexpected error"; of a file that a paste would replace its sentence alone. Any other as before.
    #[test]
    fn a_trash_error_without_words_is_not_shown_raw() {
        for raw in trash_unsaid_texts() {
            for (lang, deleted, replaced) in [
                ("en", "a.jpg: unexpected error", "\"a.jpg\" was already there and could not be moved to the trash: it was not replaced and is unchanged."),
                ("it", "a.jpg: errore imprevisto", "\"a.jpg\" c'era già e non si è potuto spostare nel cestino: non è stato sostituito ed è intatto."),
            ] {
                let i18n = I18n::new(lang);
                assert_eq!(i18n.deletion_failed("made-up/a.jpg", "error-detail", &raw), deleted, "{raw}");
                let detail = format!("a.jpg\u{1}{raw}");
                assert_eq!(i18n.error(REPLACED_TRASH, &detail), replaced, "{raw}");
                assert_eq!(crate::save_dialogs::plain(&i18n.error_md(REPLACED_TRASH, &detail)), replaced, "{raw}");
            }
        }
        let i18n = I18n::new("en");
        for other in [DENIED, "timeout", crate::stick::GONE] {
            assert_eq!(i18n.deletion_failed("made-up/a.jpg", "error-detail", other), i18n.error("error-detail", other));
        }
    }

    /// The `trash` crate on Windows, a photo saved while another program holds it (Windows 11, 27/12):
    /// said in words, not as the code came. The path is made up.
    #[test]
    fn windows_trash_in_use() {
        let bin = r#"Error during a `trash` operation: Os { code: -2144927705, description: "windows error: C:\\a.jpg: the source is in use by another process (0x80270027)" }"#;
        let system = r#"Error during a `trash` operation: Os { code: -2147024864, description: "windows error: made up (0x80070020)" }"#;
        for t in [bin, system] {
            assert_eq!(recognise(t), Some((Kind::InUse, None)), "{t}");
            assert!(!gone(t) && !cancelled(t), "{t}");
            let i18n = I18n::new("it");
            assert_eq!(i18n.error("error-detail", t), i18n.fault(Kind::InUse, None));
        }
    }

    /// The ids of the errors and of what the system said (`error-…`, `fault-…`), from the English
    /// messages.
    fn error_ids() -> Vec<String> {
        let ftl = include_str!("../locales/en.ftl");
        let ids = ftl.lines().filter_map(|l| l.split_once(" =").map(|(id, _)| id.to_string()));
        ids.filter(|id| (id.starts_with("error-") || id.starts_with("fault-")) && !id.contains(' ')).collect()
    }

    /// Piero, 28/11: the bold of a message only where it shows as bold. Every error, in both
    /// languages and with every kind of detail (a name with `*` and `_`, a library's text, what the
    /// system said, a name with the server's answer): the plain text (the error bar, the log,
    /// Copy) has no `**` and the detail as it is; the Markdown of a message window says the same
    /// words.
    #[test]
    fn errors_plain_where_plain() {
        let denied = "PermissionDenied (permanent) at write, context: { service: fs, path: a/b_c*.jpg } => permission denied, source: Permission denied (os error 13)";
        let details = ["al*bum_1", "connection reset: a_b `x`", denied, "c*d.jpg\u{1}550 read error", ""];
        let ids = error_ids();
        assert!(ids.len() > 60 && ids.iter().any(|id| id == "fault-denied"), "{ids:?}");
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            for id in &ids {
                for d in details {
                    let plain = i18n.error(id, d);
                    assert!(!plain.contains("**"), "{lang} {id} {d:?}: {plain}");
                    assert_eq!(crate::save_dialogs::plain(&i18n.error_md(id, d)), plain, "{lang} {id} {d:?}");
                }
            }
        }
    }

    /// Piero, 28/11: in a message window an error says in bold the name, the folder or the server
    /// it is about, kept as it is inside (`md`); the error bar says it plainly.
    #[test]
    fn errors_say_the_name_in_bold() {
        let denied = "PermissionDenied (permanent) at write, context: { service: fs, path: a/b_c*.jpg } => permission denied, source: Permission denied (os error 13)";
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            // The name in bold, alone or with its quotation marks.
            let bold_as = |id: &str, detail: &str, want: String| {
                let text = i18n.error_md(id, detail);
                assert!(text.contains(&want), "{lang} {id}: {want} not there: {text}");
                assert!(!i18n.error(id, detail).contains("**"), "{lang} {id}");
            };
            let bold = |id: &str, detail: &str, name: &str| bold_as(id, detail, format!("**{}**", md(name)));
            let quoted = |id: &str, detail: &str, name: &str| bold_as(id, detail, format!("**\"{}\"**", md(name)));
            for id in ["error-server-silent", "error-login-ssh", "error-host-unknown", "error-host-changed", "error-key-failed", "error-key-failed-open", "error-cert-unknown"] {
                bold(id, "nas_1.lan", "nas_1.lan");
            }
            for id in ["error-path", NOT_FOUND, "error-exists", "error-paste-inside", "error-too-deep", "error-ftp-listing-too-big", "error-move-not-told", "error-no-host", "error-unsupported"] {
                bold(id, "a/al*bum_1/", "a/al*bum_1/");
            }
            for id in ["error-phone-left", "error-phone-copy-unseen", "error-phone-copy-lost", "error-copy-not-made", "error-copy-not-whole", "error-save-not-whole", "error-pc-space", "error-phone-space", crate::model_gltf::MISSING_BIN, crate::model_gltf::OUTSIDE_BIN] {
                bold(id, "v*d_1.mp4", "v*d_1.mp4");
            }
            quoted(source::BAD_NAME, "x_y*.jpg", "x_y*.jpg");
            quoted(crate::mtp::NAME_REFUSED, "x_y*.jpg", "x_y*.jpg");
            quoted(SERVER_CUT, "c*d.jpg\u{1}550 read error", "c*d.jpg");
            // What the system said, with the file's name: inside another error's sentence too.
            quoted("error-detail", denied, "b_c*.jpg");
            quoted("error-trash-failed", denied, "b_c*.jpg");
        }
    }

    /// Piero, 28/11: `error` is the text of the places that show it as it is (the error bar, the
    /// log, Copy), never with the `**` of a message window. Not only the `error-` and `fault-`
    /// messages: every id the program may hand to it (a picture too large, a file left out by
    /// Convert, a model or a drawing beyond its cap, a GLB cut short), whatever the detail.
    #[test]
    fn error_is_plain_for_every_id() {
        let ftl = include_str!("../locales/en.ftl");
        let ids: Vec<&str> = ftl.lines().filter_map(|l| l.split_once(" =").map(|(id, _)| id)).filter(|id| !id.starts_with('#') && !id.contains(' ')).collect();
        assert!(ids.len() > 1000, "{} ids", ids.len());
        let too_large = format!("{}\u{1}a_b*.jpg", crate::pixel_limit::TOO_LARGE);
        let details = ["al*bum_1", "c*d.jpg\u{1}550 read error", "1000 10 a*b", too_large.as_str(), ""];
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            for id in &ids {
                for d in details {
                    let plain = i18n.error(id, d);
                    assert!(!plain.contains("**"), "{lang} {id} {d:?}: {plain}");
                }
            }
        }
    }
    /// Audit 2.30 (Q30): the errors of transfers and of files read whole that reached the user in
    /// English, said in each language with the file's name, and the size where there is one.
    #[test]
    fn q30_errors_with_a_name_said() {
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            for id in ["error-transfer-lost", "error-file-shrank", "error-file-grew", "error-file-changed", "error-not-a-link"] {
                let text = i18n.error(id, "a b.jpg\u{1}");
                assert!(text.contains("\"a b.jpg\"") && !text.contains(id) && !text.contains(['\u{1}', '(']), "{lang} {id}: {text}");
                assert!(i18n.error_md(id, "a*b.jpg\u{1}").contains(&format!("**\"{}\"**", md("a*b.jpg"))), "{lang} {id}");
            }
            for id in ["error-longer-than-said", "error-over-half-memory"] {
                let text = i18n.error(id, "a.png\u{1}1048576");
                let size = crate::human::size(&i18n, 1 << 20);
                assert!(text.contains("\"a.png\"") && text.contains(&size) && !text.contains(id) && !text.contains("1048576"), "{lang} {id}: {text}");
                assert!(i18n.error_md(id, "a.png\u{1}1048576").contains(&size), "{lang} {id}");
            }
        }
    }

    /// P267 (Piero, 24/12): an error of a phone that travelled as text (a thumbnail, a file of a job,
    /// a model exported, a video turned) lost its id, and mtp-rs's words were shown as they are,
    /// "device disconnected". Wherever such a text is shown it is said as the phone unplugged, or as
    /// one that answers no more, in both languages.
    #[test]
    fn p267_a_phone_gone_is_never_said_in_the_words_of_its_library() {
        use mtp_rs::Error as E;
        let aborted = || E::Other { detail: "HRESULT 0x800703e3: made up".into() };
        let all = [(E::Disconnected, true), (aborted(), true), (E::Timeout, false), (E::NoAnswer, false), (E::NoAnswerAfterData, false)];
        for (e, unplugged) in all {
            let raw = e.to_string();
            let words = match unplugged {
                true => ["The phone was disconnected.", "Il telefono è stato scollegato."],
                false => ["The phone stopped answering: it may have been disconnected or locked.", "Il telefono ha smesso di rispondere: forse è stato scollegato o bloccato."],
            };
            for (lang, words) in ["en", "it"].into_iter().zip(words) {
                let i18n = I18n::new(lang);
                assert_eq!(i18n.error("error-detail", &raw), words);
                assert_eq!(crate::save_dialogs::plain(&i18n.error_md("error-detail", &raw)), words);
                assert_eq!(i18n.told(&raw), words);
                assert_eq!(i18n.load_error(&format!("{}{raw}", crate::thumb_queue::NOT_TRIED)), words);
                assert_eq!(i18n.brief("error-detail", &raw).as_deref(), Some(words));
                let (id, detail) = job_failed("a.mp4", &raw);
                assert_eq!(i18n.error(id, &detail), i18n.t_args(id, &[("detail", &format!("a.mp4: {words}"))]));
                for text in [i18n.cannot_load("a.jpg", &raw), under(i18n.not_opened("a.jpg", &raw)), i18n.told_in("error-mount", &raw), i18n.told_plainly("convert-error", &raw, "convert-error-other")] {
                    assert!(text.contains(words) && !text.contains(&raw), "{lang}: {text}");
                }
            }
        }
        // Another error of the phone, and one that only names those words, stay as they are.
        for other in ["device error: GeneralError", "a.jpg: operation timed out", "device disconnected.jpg"] {
            assert_eq!(recognise(other), None);
        }
    }

    /// Fable's reading of the texts (7/12, block 1, 13): the errors whose sentence says it all
    /// show no raw text of the phone, the server or the trash under it, in either language and in
    /// a message window; why stays when it can be said plainly, and no sentence waits for a detail.
    #[test]
    fn fable_alone_without_the_raw_detail() {
        let ftl = [include_str!("../locales/en.ftl"), include_str!("../locales/it.ftl")];
        for id in ALONE {
            for text in ftl {
                let start = text.find(&format!("\n{id} =")).unwrap_or_else(|| panic!("{id} missing"));
                let entry: String = text[start + 1..].lines().enumerate().take_while(|(i, l)| *i == 0 || l.starts_with("    ")).map(|(_, l)| l).collect();
                assert!(!entry.contains("$detail"), "{entry}");
            }
            for lang in ["en", "it"] {
                let i18n = I18n::new(lang);
                assert_eq!(i18n.error(id, "device disconnected"), i18n.t_plain(id, &[]), "{lang} {id}");
                assert_eq!(i18n.error_md(id, "device disconnected"), i18n.t(id), "{lang} {id}");
                let denied = i18n.error(id, DENIED);
                assert_eq!(denied, format!("{}\n({})", i18n.t_plain(id, &[]), i18n.fault(Kind::Denied, Some("Orchid (modificata).jpg"))), "{lang} {id}");
                assert!(!denied.contains("PermissionDenied"), "{denied}");
            }
        }
        // The trash's refusal as `replace::trash_failed` sends it now: the system's text alone.
        let trash = I18n::new("it").error("error-trash-failed", DENIED);
        assert!(trash.starts_with("Non è stato possibile spostare l'originale nel cestino") && trash.contains("Accesso negato a \"Orchid (modificata).jpg\""), "{trash}");
    }

    /// Fable, 7/12 (block 3, 1-2): "Cannot save." and why under it, said plainly; a text not
    /// recognised in brackets as the detail, no longer inside the sentence ("Cannot save: timeout").
    /// The same in the window of an image kept on this computer.
    #[test]
    fn fable_save_failed_apart() {
        for (lang, cannot) in [("en", "Cannot save."), ("it", "Impossibile salvare.")] {
            let i18n = I18n::new(lang);
            assert_eq!(i18n.save_failed(&("error-detail", "timeout".into())), format!("{cannot}\n(timeout)"), "{lang}");
            let denied = i18n.save_failed(&("error-detail", DENIED.into()));
            assert_eq!(denied, format!("{cannot}\n{}", i18n.fault(Kind::Denied, Some("Orchid (modificata).jpg"))), "{lang}");
            // A sentence of ours with its own detail stays as it is said.
            let source = i18n.save_failed(&("error-source", "boom 42".into()));
            assert_eq!(source, format!("{cannot}\n{}", i18n.error("error-source", "boom 42")), "{lang}");
            assert_eq!(i18n.error_md_apart("error-detail", "a_b*c"), format!("({})", md("a_b*c")), "{lang}");
            assert_eq!(i18n.error_md_apart("error-detail", DENIED), i18n.error_md("error-detail", DENIED), "{lang}");
        }
    }

    /// Fable, 7/12 (block 3, 3-4; block 4, 8): inside a sentence's brackets, ours in the user's
    /// language and what the system said in a few words; the file of the servers said damaged in
    /// plain words.
    #[test]
    fn fable_told_inside() {
        let en = I18n::new("en");
        let denied = "PermissionDenied (permanent) at write, context: { service: fs, path: servers.json } => permission denied";
        assert_eq!(en.told_under("srv-save-failed", denied), "The servers cannot be saved.\n(access denied)");
        assert_eq!(en.told_under("srv-save-failed", "boom"), "The servers cannot be saved.\n(boom)");
        let it = I18n::new("it");
        assert_eq!(it.told_under("srv-save-failed", denied), "Impossibile salvare i server.\n(accesso negato)");
        assert_eq!(it.told_inside("edit-pick-failed", &said("edit-pick-no-answer", "")), "Impossibile prendere il colore dallo schermo: con il tasto I puoi prenderlo dall'immagine.\n(il sistema non ha risposto)");
        assert_eq!(it.told_in("vault-unreadable", &said("vault-damaged-header", "")), "Il file dei server non si legge: è rovinato");
        assert_eq!(en.told_in("error-mount", &said("mount-not-allowed", "")), "Cannot open the disk.\n(the system did not give permission)");
    }

    /// Piero, 7/12 (P26R): a save of the servers refused, on two lines, bold only the first (in
    /// brackets the bold stopped at the colon of "…are locked: unlock them…"); ours that are
    /// sentences on the second line, any other reason under it in brackets, as the detail.
    #[test]
    fn servers_not_saved_on_two_lines() {
        use crate::error_bar::bar_parts;
        let (en, it) = (I18n::new("en"), I18n::new("it"));
        let cases = [
            (&en, said("srv-locked", ""), "The servers cannot be saved.", "The saved servers are locked: unlock them with the master password."),
            (&it, said("srv-locked", ""), "Impossibile salvare i server.", "I server salvati sono bloccati: sbloccali con la password principale."),
            (&en, said("srv-read-back", ""), "The servers cannot be saved.", "The servers file was not written correctly: try again."),
            (&it, said("srv-read-back", ""), "Impossibile salvare i server.", "Il file dei server non è stato scritto bene: riprova."),
            (&en, said("srv-unreadable", ""), "The servers cannot be saved.", "The servers file cannot be read: nothing was written over it."),
            (&it, said("srv-unreadable", ""), "Impossibile salvare i server.", "Il file dei server non si legge: non è stato scritto niente al suo posto."),
        ];
        for (i18n, e, first, second) in cases {
            let text = i18n.told_under("srv-save-failed", &e);
            assert_eq!(text, format!("{first}\n{second}"));
            let parts = bar_parts(&text);
            assert_eq!((parts.lead, parts.rest, parts.lines, parts.detail), (first, "", vec![second], Vec::new()), "{text}");
        }
        let text = it.told_under("srv-save-failed", &said("vault-encrypt-failed", ""));
        assert_eq!(text, "Impossibile salvare i server.\n(cifratura non riuscita)");
        let parts = bar_parts(&text);
        assert_eq!((parts.lead, parts.lines, parts.detail), ("Impossibile salvare i server.", Vec::new(), vec!["(cifratura non riuscita)"]));
    }

    /// Defects 4 and 5 seen on Windows 11 (9/12): a NAS switched off answers on Windows "not found" with
    /// ERROR_BAD_NETPATH (53): the share out of reach, not the file gone. On Linux 53 is another
    /// error; there the network down or no route to the computer.
    #[test]
    fn a_share_out_of_reach_is_recognised_by_its_code() {
        let off = "NotFound (permanent) at read, context: { service: fs, path: foto/a.jpg } => The network path was not found. (os error 53)";
        assert!(super::unreached(true, off) && !super::unreached(false, off));
        let trash = r#"Error during a `trash` operation: Os { code: -2147024843, description: "windows error: Impossibile trovare il percorso di rete. (0x80070035)" }"#;
        assert!(super::unreached(true, trash) && !super::unreached(false, trash));
        let linux = "Unexpected (permanent) at read => No route to host (os error 113)";
        assert!(super::unreached(false, linux) && !super::unreached(true, linux));
        let gvfs = "Unexpected (permanent) at read => Input/output error (os error 5)";
        assert!(super::unreached(false, gvfs) && !super::unreached(true, gvfs));
        // The network gone on Windows (P96W, 10/12 evening), also as HRESULTs.
        for code in ["(os error 59)", "(os error 64)", "(os error 67)", "(os error 1231)", "(0x8007003B)", "(0x80070040)", "(0x80070043)", "(0x800704CF)"] {
            assert!(super::unreached(true, code), "{code}");
        }
        for gone in ["NotFound (permanent) at read => No such file or directory (os error 2)", "NotFound (permanent) at read", "(os error 3)"] {
            assert!(!super::unreached(true, gone) && !super::unreached(false, gone), "{gone}");
        }
    }
}
