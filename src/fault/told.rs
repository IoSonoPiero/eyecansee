//! Errors that travel as text (`TOLD`), and those of the files of a job (`job_failed`): made here
//! as their Fluent id with the value their words take, said in the user's language where they are
//! shown. Moved out of `fault.rs` on 2026-12-24.

use super::recognise;
use crate::i18n::I18n;
use crate::source;

/// A file of a job that failed with one of our errors that travel as text (`said`), sent as
/// "name: id\u{1}value" (`ffmpeg_files::failed`): the name, then the error in the user's language;
/// `None` for the others.
pub(super) fn failed_told(i18n: &I18n, id: &str, detail: &str) -> Option<String> {
    let (before, value) = detail.rsplit_once('\u{1}').filter(|_| id == "batch-failed")?;
    let (name, inner) = before.rsplit_once(": ")?;
    TOLD.iter().any(|(k, _)| *k == inner).then(|| format!("{name}: {}", i18n.told(&format!("{inner}\u{1}{value}"))))
}

/// Errors that travel as text (`Result<_, String>`: the downloads of updates and add-ons, the
/// saved servers, the default app), with the system's own text, which is shown as it is. Ours go
/// as their Fluent id, with the one value their words take after a `\u{1}` (`said`), and are put
/// in the user's language where they are shown (`I18n::told`), as a stalled download was: they
/// reached the user in English (audit 2.30, Q30). Each id with the name of its value: "" none,
/// "size" a number of bytes.
pub(crate) const TOLD: [(&str, &str); 56] = [
    (crate::encode::pdf::TOO_LARGE, ""),
    (crate::update::STALLED, ""),
    ("download-no-data-folder", ""),
    ("download-stopped", ""),
    // Why a download failed, by the kind of the error (`download_fault`, CAE).
    (crate::download_fault::NO_CONNECTION, ""),
    (crate::download_fault::NO_ANSWER, ""),
    (crate::download_fault::DAMAGED, ""),
    (crate::download_fault::TRY_LATER, ""),
    ("fault-denied-brief", ""),
    ("fault-read-only-brief", ""),
    ("fault-no-space-brief", ""),
    // A file of a job that failed, said after its name (`job_failed`): the others in brief, and
    // what is not recognised.
    ("fault-no-space-replace-brief", ""),
    ("fault-too-large-brief", ""),
    ("fault-not-found-brief", ""),
    ("fault-exists-brief", ""),
    ("fault-in-use-brief", ""),
    ("fault-bad-name-brief", ""),
    ("fault-unplugged-brief", ""),
    ("fault-trash-link-brief", ""),
    ("error-name-too-long", "detail"),
    (JOB_FAILED_OTHER, ""),
    (JOB_UNREADABLE, ""),
    ("update-no-file", "tag"),
    ("update-incomplete-file", "tag"),
    ("update-no-sha", "name"),
    ("update-no-signature", "tag"),
    ("update-bad-signature", "name"),
    ("update-not-our-key", "name"),
    ("update-signature-other", "name"),
    ("update-no-folder", ""),
    ("update-store-own", ""),
    ("srv-locked", ""),
    ("srv-read-back", ""),
    ("srv-unreadable", ""),
    ("vault-no-random", ""),
    ("vault-encrypt-failed", ""),
    ("vault-damaged-header", ""),
    ("vault-not-vault", ""),
    ("default-app-bad-address", "uri"),
    ("default-app-unknown-copy", ""),
    (crate::mpv::CANNOT_PLAY, ""),
    (crate::mpv::STILL_TIMEOUT, ""),
    (crate::mpv::NO_PICTURE, ""),
    (crate::mpv::INFO_TIMEOUT, ""),
    (crate::mpv::CANNOT_OPEN, ""),
    (crate::mpv::NOT_STARTED, ""),
    (crate::mpv::NOT_LOADED, ""),
    (crate::ffmpeg::SILENT, "code"),
    (crate::heic_write::TOO_LARGE, ""),
    (crate::heic_write::NO_FFMPEG, ""),
    // The system's eyedropper and udisks: said in the user's language, not as our English (7/12).
    ("edit-pick-no-answer", ""),
    ("edit-pick-no-colour", ""),
    ("edit-pick-not-here", ""),
    ("mount-not-allowed", ""),
    // A phone gone or answering no more, for a file of a job (`Kind::Phone`).
    (crate::mtp::DISCONNECTED, ""),
    ("error-phone-timeout", ""),
];

/// Ours that are sentences of their own, said on the line under the sentence they explain
/// (`told_under`).
pub(super) const OWN_LINE: &[&str] = &["srv-locked", "srv-read-back", "srv-unreadable"];

/// The error `id` of `TOLD`, with its value, as it travels.
pub(crate) fn said(id: &str, value: impl std::fmt::Display) -> String {
    debug_assert!(TOLD.iter().any(|(k, _)| *k == id), "{id} not in TOLD");
    format!("{id}\u{1}{value}")
}

/// What a file of a job that failed says when its error is not recognised (`job_failed`).
pub(crate) const JOB_FAILED_OTHER: &str = "batch-failed-other";

/// What a file of a job says when FFmpeg could not read it (`ffmpeg_said`), or when it is a damaged
/// picture (`decode::Failed`).
pub(crate) const JOB_UNREADABLE: &str = "batch-failed-unreadable";

/// The error of a file `name` of a job (Convert…, Resize…, a video turned) that failed with the
/// text `e`, as "name: id\u{1}value" (`failed_told` says it): ours as they are; a refusal of the
/// system (`recognise`, or as FFmpeg says it, `ffmpeg_said`) in brief, the name kept; anything
/// else, a library's or FFmpeg's English, `JOB_FAILED_OTHER` (Piero, 7/12: "il dettaglio grezzo
/// va nel registro"). The raw text to the log.
pub(crate) fn job_failed(name: &str, e: &str) -> source::Error {
    let (id, value) = e.split_once('\u{1}').unwrap_or((e, ""));
    // The disk gone while FFmpeg read or wrote on it (`stick::told`): that is the reason.
    if TOLD.iter().any(|(k, _)| *k == id) && !e.contains(crate::stick::GONE) {
        return ("batch-failed", format!("{name}: {id}\u{1}{value}"));
    }
    // Its sentence names the new file: said as for a picture (`batch::saved_picture`).
    if let Some(refused) = refused_name(e) {
        return refused;
    }
    log!("job: {name} failed: {e}");
    let id = recognise(e).map(|(kind, _)| kind.brief_id()).or_else(|| ffmpeg_said(e)).unwrap_or(JOB_FAILED_OTHER);
    ("batch-failed", format!("{name}: {id}\u{1}"))
}

/// The errors of a name a phone does not take: refused by it, or longer than MTP holds; and of a
/// file it did not make, naming no reason.
pub(crate) const REFUSED_NAME: [&str; 3] = [crate::mtp::NAME_REFUSED, "error-name-too-long", crate::mtp::UNEXPLAINED];

/// The error of `REFUSED_NAME` that the text `e` of an upload carries as "id\u{1}detail"
/// (`batch_files::upload_as`); `None` for any other text.
pub(crate) fn refused_name(e: &str) -> Option<source::Error> {
    let (id, detail) = e.split_once('\u{1}')?;
    REFUSED_NAME.into_iter().find(|k| *k == id).map(|k| (k, detail.to_string()))
}

/// The common errors of FFmpeg's last lines (`ffmpeg::run`), which give the system's words without
/// its code ("Error opening output files: Permission denied"): always in English, whatever the
/// language of the system. Tried by FFmpeg 7 on 7/12: a file that is not a video, a folder that
/// cannot be written, a folder that is not there.
fn ffmpeg_said(e: &str) -> Option<&'static str> {
    const SAID: [(&str, &str); 5] = [
        ("Invalid data found when processing input", JOB_UNREADABLE),
        ("No space left on device", "fault-no-space-brief"),
        ("Permission denied", "fault-denied-brief"),
        ("Read-only file system", "fault-read-only-brief"),
        ("No such file or directory", "fault-not-found-brief"),
    ];
    SAID.iter().find(|(words, _)| e.contains(words)).map(|(_, id)| *id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fault::tests::FULL;
    use crate::save_dialogs::md;

    /// Q40: an FFmpeg stopped without a word, as a file of a job has it (`ffmpeg_files::failed`):
    /// the name, then the sentence in the user's language, in the error bar and in a message
    /// window; never the id or its separator.
    #[test]
    fn ffmpeg_stopped_silent_said() {
        let cases = [
            ("en", "1", "clip: 1.mp4: FFmpeg stopped without saying why (exit code 1)."),
            ("en", "-1073741819", "clip: 1.mp4: FFmpeg stopped without saying why (exit code -1073741819)."),
            ("en", "none", "clip: 1.mp4: FFmpeg stopped without saying why."),
            ("it", "1", "clip: 1.mp4: FFmpeg si è fermato senza dire perché (codice 1)."),
            ("it", "-1073741819", "clip: 1.mp4: FFmpeg si è fermato senza dire perché (codice -1073741819)."),
            ("it", "none", "clip: 1.mp4: FFmpeg si è fermato senza dire perché."),
        ];
        for (lang, code, want) in cases {
            let i18n = I18n::new(lang);
            let (id, detail) = crate::ffmpeg_files::failed("clip: 1.mp4", said(crate::ffmpeg::SILENT, code));
            assert_eq!(i18n.error(id, &detail), want, "{lang} {code}");
            assert_eq!(i18n.error_md(id, &detail), md(want), "{lang} {code}");
        }
        // Only ours, and only after a file's name in a job.
        let en = I18n::new("en");
        assert_eq!(failed_told(&en, "batch-failed", "a.mp4: x\u{1}y"), None);
        assert_eq!(failed_told(&en, "error-detail", &said(crate::ffmpeg::SILENT, 1)), None);
    }

    /// VIDTRO: an FFmpeg that could not read the original to its end (`ffmpeg::run`), as a file of a
    /// job has it: the name, then the words of a file that cannot be read, in the user's language.
    #[test]
    fn an_original_not_read_to_its_end_said() {
        for (lang, want) in [("en", "clip: 1.mkv: the file is damaged or cannot be read"), ("it", "clip: 1.mkv: il file è rovinato o non si legge")] {
            let i18n = I18n::new(lang);
            let (id, detail) = crate::ffmpeg_files::failed("clip: 1.mkv", said(JOB_UNREADABLE, ""));
            assert_eq!((i18n.error(id, &detail), i18n.error_md(id, &detail)), (want.to_string(), md(want)), "{lang}");
        }
    }

    /// Blocco 4, voce 10: a file of a job that failed (`job_failed`) keeps its name in the
    /// summary; a refusal of the system is said in brief after it, ours as they are, and a
    /// library's or FFmpeg's English never: "unexpected error", the raw text in the log. Before,
    /// a full disk lost the name ("Sul disco non c'è più spazio: …" for which file?).
    #[test]
    fn job_errors_said_with_the_name() {
        let it = I18n::new("it");
        let shown = |name: &str, e: &str| {
            let (id, detail) = job_failed(name, e);
            (it.error(id, &detail), it.error_md(id, &detail))
        };
        let cases = [
            ("a.png", FULL, "a.png: sul disco non c'è più spazio"),
            ("clip: 1.mp4", "Permission denied (os error 13)", "clip: 1.mp4: accesso negato"),
            ("b.jpg", "PermissionDenied (permanent) at write, context: { service: fs, path: x/b.jpg } => permission denied", "b.jpg: accesso negato"),
            ("c.mp4", "Error opening output file /tmp/x.mkv.", "c.mp4: errore imprevisto"),
            ("d.webp", "VP8_ENC_ERROR_OUT_OF_MEMORY", "d.webp: errore imprevisto"),
            // FFmpeg's last lines, as FFmpeg 7 wrote them (`ffmpeg::run`).
            ("g.mp4", "[in#0 @ 0x5] Error opening input: Invalid data found when processing input\nError opening input file /tmp/g.mp4.\nError opening input files: Invalid data found when processing input", "g.mp4: il file è rovinato o non si legge"),
            ("h.mp4", "[out#0/matroska @ 0x5] Error opening output /tmp/x/out.mkv: Permission denied\nError opening output file /tmp/x/out.mkv.\nError opening output files: Permission denied", "h.mp4: accesso negato"),
            ("i.mp4", "av_interleaved_write_frame(): No space left on device", "i.mp4: sul disco non c'è più spazio"),
            ("e.heic", &said(crate::heic_write::NO_FFMPEG, ""), "e.heic: Nessun FFmpeg su questo computer sa salvare in HEIC."),
            ("f.mp4", crate::mpv::CANNOT_PLAY, "f.mp4: Il motore video non riesce a riprodurre questo file."),
            // A name longer than MTP holds (`upload_as`): which file it is, then the sentence.
            ("j.mp4", "error-name-too-long\u{1}255", "j.mp4: Il nome è troppo lungo per il telefono: 255 caratteri, mentre un telefono ne accetta al massimo 254 (un'emoji conta per due).\nAccorcialo e riprova; sul telefono non è stato scritto niente."),
        ];
        for (name, e, want) in cases {
            assert_eq!(shown(name, e), (want.to_string(), md(want)), "{name} {e}");
        }
        let en = I18n::new("en");
        let (id, detail) = job_failed("a.png", FULL);
        assert_eq!(en.error(id, &detail), "a.png: no space left on the disk");
        let (id, detail) = job_failed("c.mp4", "Conversion failed!");
        assert_eq!(en.error(id, &detail), "c.mp4: unexpected error");
        // Not made by a phone that gives no reason: the sentence of a picture, which names it.
        let (id, detail) = job_failed("d.mp4", "error-phone-not-made\u{1}d.mp4");
        assert_eq!((id, detail.as_str()), (crate::mtp::UNEXPLAINED, "d.mp4"));
        // As it was sent before: the kind recognised, the name lost.
        assert!(!it.error("batch-failed", &format!("a.png: {FULL}")).contains("a.png"));
    }

    /// Audit 2.30 (Q30): every error of `TOLD` has its words in each language, with its value
    /// where it takes one; any other text (the system's) stays as it is, under the sentence as
    /// its detail in `told_in`, while ours goes in the sentence.
    #[test]
    fn q30_told_in_every_language() {
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            for (id, key) in TOLD {
                let text = i18n.told(&said(id, "12345"));
                assert!(!text.is_empty() && !text.contains(id) && !text.contains(['\u{1}', '{', '}', '$']), "{lang} {id}: {text}");
                assert_eq!(text.contains("12345"), !key.is_empty() && key != "size", "{lang} {id}: {text}");
            }
            let raw = "Permission denied (os error 13)";
            assert_eq!(i18n.told(raw), raw);
            assert_eq!(i18n.told_in("srv-save-failed", raw), crate::error_bar::with_detail(&i18n.t_args("srv-save-failed", &[("detail", raw)]), raw));
            let ours = said("srv-locked", "");
            assert_eq!(i18n.told_in("srv-save-failed", &ours), i18n.t_args("srv-save-failed", &[("detail", &i18n.t("srv-locked"))]));
        }
    }

    /// Audit 4.16 (Q30): the errors of a video's still (`mpv::still`) said in the user's language
    /// where the viewer says a file that does not open (`cannot_load`), not in English. They
    /// travel as they are, `CANNOT_PLAY` compared by the slideshow (`known_unreadable`).
    #[test]
    fn still_errors_in_every_language() {
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            for e in [crate::mpv::CANNOT_PLAY, crate::mpv::STILL_TIMEOUT, crate::mpv::NO_PICTURE] {
                assert!(TOLD.iter().any(|(k, key)| *k == e && key.is_empty()), "{e} not in TOLD");
                let shown = i18n.cannot_load("clip.mp4", e);
                assert!(shown.contains(&i18n.told(e)) && !shown.contains(e), "{lang} {e}: {shown}");
            }
        }
        let it = I18n::new("it");
        assert_eq!(it.cannot_load("clip.mp4", crate::mpv::CANNOT_PLAY), "Impossibile aprire clip.mp4\nIl motore video non riesce a riprodurre questo file.");
    }

    /// Audit 4.16 (MI, Q30): the errors of a video's details (`mpv::info`), the note of the
    /// metadata panel (`meta_panel`, `told`), said in the user's language, not in English.
    #[test]
    fn info_errors_in_every_language() {
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            for e in [crate::mpv::INFO_TIMEOUT, crate::mpv::CANNOT_OPEN] {
                assert!(TOLD.iter().any(|(k, key)| *k == e && key.is_empty()), "{e} not in TOLD");
                let shown = i18n.told(e);
                assert!(!shown.is_empty() && shown != e && !shown.contains(e), "{lang} {e}: {shown}");
            }
        }
        let it = I18n::new("it");
        assert_eq!(it.told(crate::mpv::INFO_TIMEOUT), "I dati del video non sono arrivati entro 20 secondi.");
        assert_eq!(it.told(crate::mpv::CANNOT_OPEN), "Il motore video non riesce ad aprire questo file.");
    }

    /// Audit 4.16 (ME, Q30): the errors of the video engine that does not start or does not take
    /// the file (`Mpv::new`, `Mpv::load`) said in the user's language, not in English: in the
    /// metadata panel (`told`) and in the viewer, the player and the thumbnails (`cannot_load`).
    #[test]
    fn engine_errors_in_every_language() {
        let raw = ["mpv_create", "mpv_initialize", "mpv_render_context_create"].map(crate::mpv::not_started).into_iter();
        let raw = raw.chain(["mpv_stream_cb_add_ro: error -1", "mpv loadfile: error -13"].map(|d| crate::mpv::not_loaded(d.into())));
        for e in raw {
            assert!(TOLD.iter().any(|(k, key)| *k == e && key.is_empty()), "{e} not in TOLD");
            for lang in ["en", "it"] {
                let i18n = I18n::new(lang);
                let (told, shown) = (i18n.told(&e), i18n.cannot_load("clip.mp4", &e));
                assert!(!told.is_empty() && !told.contains(&e) && !shown.contains(&e) && shown.contains(&told), "{lang} {e}: {told} / {shown}");
                assert!(!told.contains("mpv") && !told.contains("error"), "{lang} {e}: {told}");
            }
        }
    }
}
