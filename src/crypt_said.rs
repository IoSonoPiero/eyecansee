//! What encrypting and decrypting with a password (#19) say, without the interface: the error of a
//! job, its report, the sentence about the originals before they are destroyed.

use std::path::Path;

use crate::crypt::{Decrypted, Error, Left, Phase, Promise, Remaining, Skip, Why};
use crate::crypt_job::Done;
use crate::i18n::I18n;
use crate::notice_list::{Entry, Part, common_folder, told, with_guide};
use crate::save_dialogs::{Notice, md, plain};

/// The page of the guide.
pub(crate) const HELP: &str = "help:encrypt";

fn name(path: &Path) -> String {
    md(&path.file_name().unwrap_or(path.as_os_str()).to_string_lossy())
}

/// Before: what becomes of the originals in a place that can promise `p` (Markdown).
pub(crate) fn will(i18n: &I18n, p: Promise) -> String {
    i18n.t(match p {
        Promise::Gone => "crypt-will-platters",
        Promise::Flash => "crypt-will-flash",
        // The last two are of a file, not of a place.
        Promise::Unsure(Why::Snapshots | Why::Elsewhere) => "crypt-will-snapshots",
        Promise::Unsure(Why::UnknownDisk | Why::OtherName) => "crypt-will-unknown",
    })
}

/// That the sidecars `stay` are not encrypted, with their names (Markdown): the first ones of many.
pub(crate) fn staying(i18n: &I18n, stay: &[String]) -> String {
    const NAMED: usize = 3;
    let mut names: Vec<String> = stay.iter().take(NAMED).map(|p| format!("\"{}\"", md(crate::source::name(p)))).collect();
    if stay.len() > NAMED {
        names.push("…".into());
    }
    i18n.t_args("crypt-sidecar-stays", &[("n", &stay.len().to_string()), ("names", &names.join(", "))])
}

/// Why a job stopped (Markdown); never the password. Cancel says nothing: it is not asked here.
pub(crate) fn error(i18n: &I18n, e: &Error) -> String {
    let size = |bytes: u64| crate::human::size(i18n, bytes);
    let named = |id: &str, name: &str| i18n.t_args(id, &[("name", name)]);
    match e {
        Error::Stopped => String::new(),
        Error::WrongPassword => i18n.t("crypt-err-password"),
        Error::NotAge => i18n.t("crypt-err-not-age"),
        Error::NewerAge => i18n.t("crypt-err-newer"),
        Error::NotPassword => i18n.t("crypt-err-key"),
        Error::TooMuchWork => i18n.t("crypt-err-work"),
        Error::Damaged(at) => i18n.t_args("crypt-err-damaged", &[("where", &size(*at))]),
        Error::UnsafeName(n) => named("crypt-err-name", &md(n)),
        Error::Sealed(p) => named("crypt-err-sealed", &name(p)),
        Error::NoSpace { needed, free } => i18n.t_args("crypt-err-space", &[("needed", &size(*needed)), ("free", &size(*free))]),
        // The one place of this sentence, for the encryption (D252).
        Error::TooLargeForDisk => i18n.t("crypt-err-fat"),
        Error::Changed(p) => named("crypt-err-changed", &name(p)),
        Error::Different(p) => named("crypt-err-check", &name(p)),
        Error::OtherDisk(p) => named("crypt-err-disk", &name(p)),
        Error::Nothing => i18n.t("crypt-err-nothing"),
        Error::Read(p, e) => i18n.t_args("crypt-err-read", &[("name", &name(p)), ("reason", &md(&reason(i18n, &e.to_string())))]),
        Error::Write(e) => i18n.t_args("crypt-err-write", &[("reason", &md(&reason(i18n, &e.to_string())))]),
    }
}

/// The message of an encryption that failed: nothing of it is left, the originals are as they were.
pub(crate) fn not_encrypted(i18n: &I18n, e: &Error) -> Notice {
    problem(i18n.t("crypt-err-title"), format!("{}\n\n{}", error(i18n, e), i18n.t("crypt-untouched")))
}

pub(crate) fn not_decrypted(i18n: &I18n, e: &Error) -> Notice {
    problem(i18n.t("decrypt-err-title"), error(i18n, e))
}

/// A job that broke down in `phase`. The originals are said untouched only before their turn.
pub(crate) fn broken(i18n: &I18n, phase: Phase) -> Notice {
    let e = Error::Write(std::io::Error::other(i18n.t("batch-failed-other")));
    match phase {
        Phase::Decrypting => not_decrypted(i18n, &e),
        Phase::Destroying => problem(i18n.t("crypt-part-title"), i18n.t("batch-failed-other")),
        Phase::Encrypting | Phase::Checking => not_encrypted(i18n, &e),
    }
}

fn problem(title: String, text: String) -> Notice {
    Notice { warning: true, job: true, help: Some(HELP), ..Notice::new(title, text) }
}

/// The report of an encryption.
pub(crate) fn encrypted(i18n: &I18n, d: &Done) -> Notice {
    let t = |id| i18n.t(id);
    let mut lines = vec![i18n.t_args("crypt-done", &[("n", &d.files.to_string()), ("name", &name(&d.path))])];
    if d.path != d.wanted {
        lines.push(i18n.t_args("crypt-taken", &[("name", &name(&d.wanted)), ("new", &name(&d.path))]));
    }
    lines.push(t(if d.checked { "crypt-checked" } else { "crypt-not-checked" }));
    let (said, gone) = d.destroyed.as_ref().map_or((Vec::new(), Vec::new()), |did| (gone(i18n, did.gone.iter().map(|g| g.1)), did.gone.iter().map(|g| g.1).collect()));
    lines.extend(said);
    if d.traces {
        lines.push(t("crypt-traces"));
    }
    if !d.stay.is_empty() {
        lines.push(staying(i18n, &d.stay));
    }
    let left = d.destroyed.as_ref().map_or(&[][..], |did| &did.left);
    let parts = vec![
        Part::of(i18n, "crypt-skipped", "", entries(d.skipped.iter().map(|(p, why)| (p.as_path(), skip(i18n, why))))),
        Part::of(i18n, "crypt-left", "", entries(left.iter().map(|(p, why)| (p.as_path(), left_why(i18n, why))))),
    ];
    let partly = !d.skipped.is_empty() || !d.stay.is_empty() || !left.is_empty();
    let intro = lines.join("\n\n");
    let notice = with_guide(i18n, told(i18n, t(if partly { "crypt-part-title" } else { "crypt-done-title" }), [&intro, &intro], parts), HELP);
    // Something still readable by anyone, though all went as asked.
    let seen = d.traces || !d.stay.is_empty() || gone.contains(&Promise::Unsure(Why::OtherName));
    Notice { job: true, warning: notice.warning || seen, ..notice }
}

/// The report of a decryption.
pub(crate) fn decrypted(i18n: &I18n, d: &Decrypted) -> Notice {
    let mut text = i18n.t_args("decrypt-done", &[("name", &name(&d.path))]);
    if d.path != d.wanted {
        text = format!("{text}\n\n{}", i18n.t_args("decrypt-taken", &[("name", &name(&d.wanted)), ("new", &name(&d.path))]));
    }
    Notice { job: true, ended: true, help: Some(HELP), ..Notice::new(i18n.t("decrypt-done-title"), text) }
}

/// A sentence for each thing that can be said of the files destroyed, with how many they are.
fn gone(i18n: &I18n, promises: impl Iterator<Item = Promise> + Clone) -> Vec<String> {
    let kinds = [
        (Promise::Gone, "crypt-gone-platters"),
        (Promise::Flash, "crypt-gone-flash"),
        (Promise::Unsure(Why::Snapshots), "crypt-gone-snapshots"),
        (Promise::Unsure(Why::UnknownDisk), "crypt-gone-unknown"),
        (Promise::Unsure(Why::Elsewhere), "crypt-gone-elsewhere"),
        (Promise::Unsure(Why::OtherName), "crypt-gone-other-name"),
    ];
    let count = |kind| promises.clone().filter(|p| *p == kind).count();
    let mut said: Vec<String> = kinds.into_iter().filter(|(k, _)| count(*k) > 0).map(|(k, id)| i18n.t_args(id, &[("n", &count(k).to_string())])).collect();
    if cfg!(windows) && !said.is_empty() {
        said.push(i18n.t("crypt-gone-windows"));
    }
    said
}

/// The lines of a list: each item from the folder they share on, with why.
fn entries<'a>(items: impl Iterator<Item = (&'a Path, String)>) -> Vec<Entry> {
    let items: Vec<(String, String)> = items.map(|(p, why)| (p.to_string_lossy().into_owned(), why)).collect();
    let top = common_folder(items.iter().map(|(p, _)| p.as_str())).to_string();
    items.iter().map(|(p, why)| entry(&top, p, why)).collect()
}

fn entry(top: &str, path: &str, why: &str) -> Entry {
    Entry { why: why.into(), whole: Some(format!("{path}: {why}")), ..Entry::below(top, path) }
}

fn skip(i18n: &I18n, why: &Skip) -> String {
    match why {
        Skip::Link => i18n.t("crypt-skip-link"),
        Skip::NotAFile => i18n.t("crypt-skip-not-file"),
        Skip::Name => i18n.t("crypt-skip-name"),
        Skip::Unreadable(e) => i18n.t_args("crypt-skip-unreadable", &[("reason", &reason(i18n, e))]),
    }
}

/// The originals of a destruction cut short that the user chose to delete, and are still there: with
/// their whole paths, as in the window that asked. A hidden name alone tells nobody which file it is.
pub(crate) fn still_there(i18n: &I18n, kept: &[(Remaining, Left)]) -> Notice {
    let why = |f: &Remaining, why| if f.unreached() { left_why(i18n, why) } else { hidden_why(i18n, why) };
    let part = Part::of(i18n, "crypt-left", "", kept.iter().map(|(f, left)| entry("", &f.path.to_string_lossy(), &why(f, left))).collect());
    with_guide(i18n, told(i18n, crate::crypt_left::title(i18n, kept.len()), ["", ""], vec![part]), HELP)
}

/// What the system said, in the words the program has for it ("access denied"); any other as it is.
/// Of a file left under its hidden name, that comes before: nothing else says where it is.
fn reason(i18n: &I18n, e: &str) -> String {
    if let Some((at, why)) = e.rsplit_once(Left::AT) {
        return format!("{at}: {}", reason(i18n, why));
    }
    i18n.told_known(e).unwrap_or_else(|| e.to_string())
}

/// Plain text, as the reasons of every list.
fn left_why(i18n: &I18n, why: &Left) -> String {
    match why {
        Left::Changed => i18n.t("crypt-left-changed"),
        Left::NoCopy => i18n.t("crypt-left-no-copy"),
        Left::Stopped => i18n.t("crypt-left-stopped"),
        Left::NotEmpty => i18n.t("crypt-left-not-empty"),
        Left::Refused(e) => i18n.t_args("crypt-left-refused", &[("reason", &reason(i18n, e))]),
        Left::Ruined(e) => plain(&i18n.t_args("crypt-left-ruined", &[("reason", &md(&reason(i18n, e)))])),
    }
}

/// `left_why` of one under its hidden name: it may be written over in part, so it is not said untouched,
/// nor as the user left it (audit 30/12 R16.3).
fn hidden_why(i18n: &I18n, why: &Left) -> String {
    match why {
        Left::Changed => i18n.t("crypt-hidden-changed"),
        Left::NoCopy => i18n.t("crypt-hidden-no-copy"),
        Left::Refused(e) => i18n.t_args("crypt-hidden-refused", &[("reason", &reason(i18n, e))]),
        _ => left_why(i18n, why),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::crypt::Destroyed;

    /// Made-up paths.
    fn done(destroyed: Option<Destroyed>) -> Done {
        Done { path: "/made/up/a.jpg.age".into(), wanted: "/made/up/a.jpg.age".into(), files: 1, skipped: Vec::new(), stay: Vec::new(), checked: true, destroyed, gone: Vec::new(), traces: false }
    }

    fn all(i18n: &I18n, d: &Done) -> (String, bool, String) {
        let n = encrypted(i18n, d);
        (n.title, n.warning, format!("{}\n{}", n.text, n.copy.unwrap_or_default()))
    }

    /// A refusal of the system in the user's language, not "Permission denied (os error 13)"; what has
    /// no words of ours as it came.
    #[test]
    fn the_system_in_the_language_of_the_user() {
        let denied = || std::io::Error::from_raw_os_error(if cfg!(windows) { 5 } else { 13 });
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            let words = i18n.t("fault-denied-brief");
            let told = [
                left_why(&i18n, &Left::Refused(denied().to_string())),
                left_why(&i18n, &Left::Ruined(denied().to_string())),
                skip(&i18n, &Skip::Unreadable(denied().to_string())),
                error(&i18n, &Error::Write(denied())),
                error(&i18n, &Error::Read("/made/up/a.jpg".into(), denied())),
            ];
            assert!(told.iter().all(|t| t.contains(&words) && !t.contains("os error")), "{told:?}");
            assert!(left_why(&i18n, &Left::Refused("made-up reason".into())).ends_with("made-up reason"));
            // Left under its hidden name: where it is stays, and the marker is not shown.
            let Left::Refused(hidden) = Left::hidden(Path::new("/made/up/.0123456789abcdef"), &denied().to_string()) else { unreachable!() };
            for left in [Left::Refused(hidden.clone()), Left::Ruined(hidden)] {
                let told = left_why(&i18n, &left);
                assert!(told.contains(&format!("/made/up/.0123456789abcdef: {words}")) && !told.contains(Left::AT), "{told}");
            }
            // Of the ruined one, beside what failed: after "can be deleted" it would read as why it can.
            for (why, said) in [(denied().to_string(), words.as_str()), ("made-up reason".into(), "made-up reason")] {
                let told = left_why(&i18n, &Left::Ruined(why));
                let (before, after) = told.split_once(&format!(" ({said}): ")).expect("the reason in brackets");
                assert!(!before.is_empty() && after.ends_with('.') && !after.contains('('), "{told}");
            }
        }
    }

    /// The title says whether something was left out or left there; what is ruined, still readable
    /// elsewhere or not checked is said, never an "all went well".
    #[test]
    fn the_report_says_what_was_not_done() {
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            let (whole, partly) = (i18n.t("crypt-done-title"), i18n.t("crypt-part-title"));
            let (title, warning, text) = all(&i18n, &done(None));
            assert!(title == whole && !warning && text.contains(&plain(&i18n.t("crypt-checked"))), "{text}");
            let (_, _, text) = all(&i18n, &Done { checked: false, ..done(None) });
            assert!(!text.contains(&plain(&i18n.t("crypt-checked"))) && plain(&text).contains(&plain(&i18n.t("crypt-not-checked"))), "{text}");
            // A sidecar found to be also of another photo once the job started.
            let (title, warning, text) = all(&i18n, &Done { stay: vec!["up/a.xmp".into()], ..done(None) });
            assert!(title == partly && warning && plain(&text).contains(&plain(&staying(&i18n, &["up/a.xmp".into()]))), "{text}");
            // One left out, one ruined.
            let (title, warning, text) = all(&i18n, &Done { skipped: vec![(PathBuf::from("/made/up/T/link"), Skip::Link)], ..done(None) });
            assert!(title == partly && warning && text.contains(&i18n.t("crypt-skip-link")), "{text}");
            let left = Destroyed { gone: Vec::new(), left: vec![(PathBuf::from("/made/up/a.jpg"), Left::Ruined("made-up *reason*".into()))] };
            let (title, warning, text) = all(&i18n, &done(Some(left)));
            assert!(title == partly && warning && text.contains(&left_why(&i18n, &Left::Ruined("made-up *reason*".into()))), "{text}");
            // Its other name elsewhere: all as asked, and the triangle.
            let other = Destroyed { gone: vec![(PathBuf::from("/made/up/a.jpg"), Promise::Unsure(Why::OtherName))], left: Vec::new() };
            let (title, warning, text) = all(&i18n, &done(Some(other)));
            assert!(title == whole && warning && plain(&text).contains(&plain(&i18n.t_args("crypt-gone-other-name", &[("n", "1")]))), "{text}");
            let (_, warning, text) = all(&i18n, &Done { traces: true, ..done(Some(Destroyed::default())) });
            assert!(warning && text.contains(&plain(&i18n.t("crypt-traces"))), "{text}");
        }
    }

    /// A name taken is said with the new one, for both.
    #[test]
    fn a_name_taken_is_said() {
        let i18n = I18n::new("en");
        let (_, _, text) = all(&i18n, &Done { path: "/made/up/a (2).jpg.age".into(), ..done(None) });
        assert!(plain(&text).contains("a (2).jpg.age") && text.contains("already there"), "{text}");
        let (path, wanted) = (PathBuf::from("/made/up/a (2).jpg"), PathBuf::from("/made/up/a.jpg"));
        assert!(decrypted(&i18n, &Decrypted { path: path.clone(), wanted }).text.contains("already there"));
        assert!(!decrypted(&i18n, &Decrypted { path: path.clone(), wanted: path }).text.contains("already there"));
    }

    /// Every error is said, and those of an encryption end saying that the originals are
    /// untouched; a job that broke down while destroying them does not.
    #[test]
    fn errors_are_said() {
        let i18n = I18n::new("it");
        let io = || std::io::Error::other("made up");
        let p = || PathBuf::from("/made/up/a.jpg");
        let errors = [
            Error::WrongPassword, Error::NotAge, Error::NewerAge, Error::NotPassword, Error::TooMuchWork, Error::Damaged(4096), Error::UnsafeName("../x".into()),
            Error::NoSpace { needed: 9000, free: 1 }, Error::TooLargeForDisk, Error::Changed(p()), Error::Different(p()), Error::OtherDisk(p()), Error::Nothing, Error::Sealed(p()), Error::Read(p(), io()), Error::Write(io()),
        ];
        let said: std::collections::HashSet<String> = errors.iter().map(|e| error(&i18n, e)).collect();
        assert!(said.len() == errors.len() && !said.contains(""), "{said:?}");
        let safe = i18n.t("crypt-untouched");
        assert!(errors.iter().all(|e| not_encrypted(&i18n, e).text.ends_with(&safe) && !not_decrypted(&i18n, e).text.contains(&safe)));
        assert!(broken(&i18n, Phase::Checking).text.ends_with(&safe) && !broken(&i18n, Phase::Destroying).text.contains(&safe));
    }
}
