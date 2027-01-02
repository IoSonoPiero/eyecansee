//! The end of a copy or a move: what its message says (`transfer_notice`, `quiet_copy`), and
//! when it says it (`App::tell_transfer`).

use std::sync::atomic::Ordering;

use crate::jobs_report::Part;
use crate::save_dialogs::{Notice, md, plain};
use crate::{App, source, transfer};

impl App {
    /// The message at the end of a copy or a move into `to` (as the address bar shows it) that
    /// has something to say (`transfer_notice`), in place of the copy box; none when the program
    /// closes after the copy. Whether a window says the error that stopped it (the error bar then
    /// has not to: it was said twice, FINOP).
    pub(crate) fn tell_transfer(&mut self, p: &transfer::Progress, cut: bool, to: &str, r: &Result<(), source::Error>) -> bool {
        if self.ending.quit_after_transfer {
            return false;
        }
        // Open the folder, when it is not the one open, where the last item pasted is selected
        // already (#323, #356).
        let open = (to != crate::navigation::shown(&self.base, &self.dir)).then(|| to.to_string());
        // A part of the report of the jobs when another job's is up, or remembered for it (#328),
        // its folder there only when Convert gives none (`Report::folder`); alone it waits behind a
        // message open (#329).
        // The folder by its name, whole only in Copy (Piero, 23/12), and there the phone by its name,
        // not its serial (Piero, 26/11); Open the folder keeps the address.
        let (called, whole) = (self.folder_called(to), crate::devices::named(to, &self.devices));
        let named = [called.as_str(), whole.as_str()];
        match transfer_notice(&self.i18n, cut, named, r, p) {
            Some(n) => {
                let n = Notice { job: true, open: open.clone(), ..n };
                self.job_ended(Part::of_notice(&n), None, crate::jobs_report::Waiting::Notice(n));
            }
            // A long one (a big file the phone moved, minutes) ends with a message, not in silence
            // (Piero, 25/11), and so does a move that left originals where they were, however short
            // (FTPAVV), and one cancelled with files already replaced, which are in the trash: they
            // alone in its window (the originals go at the end of each folder, so "N of M moved"
            // would be wrong there), the count only in a report of more jobs. Any other short one
            // quietly, as before.
            None => {
                let part = quiet_copy(&self.i18n, cut, named, r, p);
                let cancelled = r.as_ref().is_err_and(|(id, _)| *id == "error-cancelled");
                if let Some(replaced) = in_trash(&self.i18n, cut, p).filter(|_| cancelled) {
                    let n = Notice { job: true, open, counted: Some([part.text, part.copy]), ended: true, ..Notice::new(part.title, replaced) };
                    self.job_ended(Part::of_notice(&n), None, crate::jobs_report::Waiting::Notice(n));
                    return false;
                }
                let long = p.begun.get().is_some_and(|t| t.elapsed() >= LONG_JOB);
                if said_alone(r, long || Done::of(p, cut).kept > 0) {
                    let n = Notice { job: true, open: open.clone(), warning: part.warning, copy: Some(part.copy.clone()), ended: true, ..Notice::new(part.title.clone(), part.text.clone()) };
                    self.job_ended(Part { folder: open, ..part }, None, crate::jobs_report::Waiting::Notice(n));
                } else {
                    self.quiet_job(part);
                }
            }
        }
        r.as_ref().is_err_and(|(id, _)| *id != "error-cancelled")
    }
}

/// The title of the end `r` of a copy (`cut`: a move): "finished" only when all that was asked is
/// done; `partly`: something was left out, or originals stayed where they were (FINOP: "Move
/// finished" stood over a file not moved), and nothing arrived at all with `none` (#454: "Partly
/// copied" stood over the only file, not read).
fn end_title(r: &Result<(), source::Error>, cut: bool, partly: bool, none: bool) -> &'static str {
    match (r, cut) {
        (Ok(()), false) if partly && none => "transfer-copied-none",
        (Ok(()), true) if partly && none => "transfer-moved-none",
        (Ok(()), false) if partly => "transfer-copied-partly",
        (Ok(()), true) if partly => "transfer-moved-partly",
        (Ok(()), false) => "transfer-copied",
        (Ok(()), true) => "transfer-moved",
        (Err((id, _)), false) if *id == "error-cancelled" => "transfer-copy-cancelled",
        (Err((id, _)), true) if *id == "error-cancelled" => "transfer-move-cancelled",
        (Err(_), false) => "transfer-copy-stopped",
        (Err(_), true) => "transfer-move-stopped",
    }
}

/// Whether nothing at all arrived: no file (nor a folder moved whole, counted among them), and
/// nothing written down for Undo either (an empty folder made, a sidecar alone).
fn nothing_arrived(p: &transfer::Progress) -> bool {
    p.files.load(Ordering::Relaxed) == 0 && p.did.lock().unwrap().is_empty()
}

/// Whether a copy with no list to give still ends with its own message: one that worked and has
/// something to say (`telling`: a long one, Piero, 25/11; a move that left originals where they
/// were, FTPAVV), and one stopped by an error. The error bar said that one, but what cleared it
/// (an unplugged phone takes the window to the home folder, P7 of 26/11) left the copy stopped
/// without a word. Cancelled or short: the copy box just goes (but `in_trash`, `tell_transfer`).
fn said_alone(r: &Result<(), source::Error>, telling: bool) -> bool {
    match r {
        Ok(()) => telling,
        Err((id, _)) => *id != "error-cancelled",
    }
}

/// The part of a copy that ended with nothing to say alone, for a report with more jobs:
/// cancelled, finished, or stopped by an error (`r`); `cut`: a move. The triangle when it was
/// stopped by an error or left originals where they were, not when the user stopped it. `to`: the
/// folder's name, and its address for Copy.
pub(crate) fn quiet_copy(i18n: &crate::i18n::I18n, cut: bool, to: [&str; 2], r: &Result<(), crate::source::Error>, p: &crate::transfer::Progress) -> Part {
    let (files, total) = (p.files.load(Ordering::Relaxed), p.files_total.load(Ordering::Relaxed));
    let done = Done::of(p, cut);
    // Copied, but the original still there: not moved.
    let files = files.saturating_sub(done.kept);
    let cancelled = r.as_ref().is_err_and(|(id, _)| *id == "error-cancelled");
    let [text, whole] = in_folder(to, |dir| match r {
        Err(_) if cancelled && total == 0 => i18n.t_args("transfer-to", &[("dir", dir)]),
        // One line, as Convert's "3 files saved in …" (Piero, 24/11): the count and the folder.
        Err(_) if cancelled => i18n.t_args(if cut { "transfer-moved-before-cancel" } else { "transfer-done-before-cancel" }, &[("n", &files.to_string()), ("total", &total.to_string()), ("dir", dir)]),
        // How many files and folders, where; how much, in how long; the items skipped (#356).
        Ok(()) => ended_lines(i18n, &done, dir),
        Err(e) => stopped_lines(i18n, cut, dir, e, p, false),
    });
    let warning = !cancelled && (r.is_err() || done.kept > 0);
    Part { title: i18n.t(end_title(r, cut, done.kept > 0, nothing_arrived(p))), copy: plain(&whole), text, groups: Vec::new(), warning, help: None, folder: None }
}

/// What `say` says of the folder `to` (Markdown), for its name and for its address.
fn in_folder(to: [&str; 2], say: impl Fn(&str) -> String) -> [String; 2] {
    to.map(|dir| say(&md(&crate::navigation::as_text(&crate::address::without_password(dir)))))
}

/// The top of the message of a copy (`cut`: a move) into `dir` (Markdown already) stopped by the
/// error `e`: what was done before it, then the error in its paragraph, its first line in bold (P7 of 26/11: a phone
/// unplugged; the error bar that said it, a change of place clears). The same with a list under it
/// (audit F.6 (b) of 27/11: that one said only where). Under the count, the files only copied, their
/// originals still there (D350, `only_copied`). Last, the files a move replaced (`in_trash`). For a
/// phone gone, or a disk unplugged (D434), the error comes first, alone, and after the count how many
/// did not arrive (P267, Piero, 26/12: "in evidenza in alto"), unless they are `listed` below under
/// that count (D441); gone before the files were counted, there is nothing else.
fn stopped_lines(i18n: &crate::i18n::I18n, cut: bool, dir: &str, (id, detail): &source::Error, p: &transfer::Progress, listed: bool) -> String {
    let kept = Done::of(p, cut);
    let (files, total) = (p.files.load(Ordering::Relaxed).saturating_sub(kept.kept), p.files_total.load(Ordering::Relaxed));
    let done = if total > 0 {
        let id = if cut { "transfer-moved-before-error" } else { "transfer-done-before-error" };
        i18n.t_args(id, &[("n", &files.to_string()), ("total", &total.to_string()), ("dir", dir)])
    } else {
        i18n.t_args("transfer-to", &[("dir", dir)])
    };
    let error = crate::save_dialogs::headed(&i18n.error_md(id, detail));
    let copied = only_copied(i18n, &kept);
    // Without those left out before it for a reason of their own, which have their own count below.
    let rest = if listed { 0 } else { not_arrived(p).saturating_sub(p.left_files.load(Ordering::Relaxed)) };
    let lines = match crate::mtp::unanswering(&(*id, detail.clone())) {
        true => [Some(error), (total > 0).then_some(done), copied, not_done(i18n, cut, p, rest), xmp_missing(i18n, p)],
        false => [Some(done), copied, Some(error), None, None],
    };
    lines.into_iter().flatten().chain(in_trash(i18n, cut, p)).collect::<Vec<_>>().join("\n\n")
}

/// How many files of a copy stopped by a phone gone did not arrive: with those that did, moved or only
/// copied, all of them. 0 inside one phone, which may still end the file it was given.
fn not_arrived(p: &transfer::Progress) -> usize {
    let n = p.files_total.load(Ordering::Relaxed).saturating_sub(p.files.load(Ordering::Relaxed));
    if p.inside_phone.load(Ordering::Relaxed) { 0 } else { n }
}

/// That `n` files of a copy (`cut`: a move) stopped by a phone gone did not arrive (`not_arrived`).
/// "More" under those only copied (`only_copied`), which begin with the same words. `None` for none.
fn not_done(i18n: &crate::i18n::I18n, cut: bool, p: &transfer::Progress, n: usize) -> Option<String> {
    let id = match cut {
        true if Done::of(p, cut).kept > 0 => "transfer-others-not-moved-after-error",
        true => "transfer-not-moved-after-error",
        false => "transfer-not-done-after-error",
    };
    (n > 0).then(|| i18n.t_args(id, &[("n", &n.to_string())]))
}

/// The files a copy (`cut`: a move) that stopped (`r`) did not bring, told under one count (D441: 46 stood
/// over 13, the originals said twice): that count, how many lines its list has, and the files it stopped at
/// or never came to, named after those left out before, `failed` (CONTI3). With some of `failed` gone the count
/// does not say that the originals stayed; the last says it of the others. `None` when they are not known:
/// inside one phone, or stopped before they were counted. Nor when the folder they come from is gone, or one of `failed`.
fn one_count(i18n: &crate::i18n::I18n, cut: bool, r: &Result<(), source::Error>, p: &transfer::Progress, failed: &[(String, source::Error)]) -> Option<(String, usize, Vec<String>, Option<String>)> {
    let e = r.as_ref().err()?;
    let (missing, planned) = (not_arrived(p), p.planned.lock().unwrap());
    let rest = missing.saturating_sub(p.left_files.load(Ordering::Relaxed)).min(planned.len());
    let (folders, files): (Vec<_>, Vec<_>) = failed.iter().map(|(path, _)| path.as_str()).partition(|path| path.ends_with('/'));
    // The one it stopped at may be among them already (`not_whole::left_out`).
    let told: std::collections::HashSet<&str> = files.iter().copied().collect();
    let rest: Vec<String> = planned[planned.len() - rest..].iter().filter(|path| !told.contains(path.as_str())).cloned().collect();
    let stopped = crate::mtp::unanswering(e) || !rest.is_empty() && !source::is_gone(e);
    if missing == 0 || !stopped || failed.is_empty() && rest.is_empty() || failed.iter().any(|(path, e)| source::is_gone(e) && path.ends_with('/')) {
        return None;
    }
    // A folder is named with its files counted, not it; a `.xmp` whose photo arrived is not a file of the
    // plan (`transfer::count`), but it was not copied.
    let counted: std::collections::HashSet<&str> = planned.iter().map(String::as_str).collect();
    let apart = files.iter().filter(|path| !counted.is_empty() && !counted.contains(*path)).count();
    let n = missing + apart;
    if files.len() > n {
        return None;
    }
    let lines = n + folders.len();
    let gone = failed.iter().filter(|(_, e)| source::is_gone(e)).count();
    if gone == 0 {
        return Some((not_done(i18n, cut, p, n)?, lines, rest, None));
    }
    let say = |id, n: usize| i18n.t_args(id, &[("n", &n.to_string())]);
    let heading = failed_heading(cut && Done::of(p, cut).kept == 0, !folders.is_empty());
    Some((say(heading, lines), lines, rest, (lines > gone).then(|| say("copy-failed-others-why", lines - gone))))
}

/// The photos that arrived without their `.xmp`, the phone gone between the two (XMPDET): none is
/// there, or the one of before. `None` for none, and inside one phone, as `not_done`.
fn xmp_missing(i18n: &crate::i18n::I18n, p: &transfer::Progress) -> Option<String> {
    let (id, n) = match (p.without_xmp.load(Ordering::Relaxed), p.old_xmp.load(Ordering::Relaxed)) {
        (0, old) => ("transfer-xmp-old", old),
        (n, _) => ("transfer-xmp-missing", n),
    };
    (n > 0 && !p.inside_phone.load(Ordering::Relaxed)).then(|| i18n.t_args(id, &[("n", &n.to_string())]))
}

/// What a move that did not reach its end says of the files already there that it replaced: how many
/// are in the trash, under their heading (Markdown). From what it did (`Did::Replaced`): a phone and
/// a server have no trash, so nothing is said there. `None` for a copy, and with no file replaced.
fn in_trash(i18n: &crate::i18n::I18n, cut: bool, p: &transfer::Progress) -> Option<String> {
    let n = p.did.lock().unwrap().iter().filter(|d| matches!(d, crate::file_undo::Did::Replaced { .. })).count();
    let say = |id: &str| i18n.t_args(id, &[("n", &n.to_string())]);
    (cut && n > 0).then(|| format!("**{}**\n{}", md(&say("transfer-in-trash-heading")), say("undo-in-trash-why")))
}

/// The links left out, in words: those of a server, or those that lead out of the folder (`Progress::links_out`).
fn links_part(i18n: &crate::i18n::I18n, cut: bool, p: &transfer::Progress, named: Vec<crate::notice_list::Entry>) -> crate::notice_list::Part {
    let (heading, why) = match (p.links_out.load(Ordering::Relaxed), cut) {
        (true, true) => ("transfer-links-out-heading", "transfer-links-out-why-moved"),
        (true, false) => ("transfer-links-out-heading", "transfer-links-out-why"),
        (false, true) => ("transfer-links-heading", "transfer-links-why-moved"),
        (false, false) => ("transfer-links-heading", "transfer-links-why"),
    };
    crate::notice_list::Part::of(i18n, heading, why, named)
}

/// What the end of a copy (`cut`: a move) into `to` has to say, all in one window
/// (`notice_list::told`, as the end of an export): the title says the whole ("Partly copied", "No
/// file copied", or "Copy stopped" when it ended at an error), then what was done and where, and
/// a part for each thing left out, each under its heading in bold with how many they are, a
/// sentence, and the names in their order. The links to folders left out (#183, only when the
/// copy worked: the log has them otherwise), with the guide's page for F1 (`Notice::help`);
/// the items left out for their name (`transfer::allowed`: #203, #205); what a move left in its
/// folders, arrived while it ran (#194); the empty folders it could not remove (FTPVUO), and why
/// unless `only_copied` says it; the files that could not be read (L17 of 2026-11-21),
/// each with why in a few words when it is known, the whole sentence in Copy; stopped by an error,
/// first, under one count of all the files that did not arrive, all named (`one_count`). It was a long error
/// in the bar (Piero, 20/11: "non si capisce niente"), then a window for each. `None` with
/// nothing to say, or when it was cancelled (`tell_transfer` then).
pub(crate) fn transfer_notice(i18n: &crate::i18n::I18n, cut: bool, to: [&str; 2], r: &Result<(), source::Error>, p: &transfer::Progress) -> Option<Notice> {
    use crate::notice_list::{Entry, Part, past_name, told, with_guide};
    if r.as_ref().is_err_and(|(id, _)| *id == "error-cancelled") {
        return None;
    }
    let links = transfer::links_to_say(r, p).unwrap_or_default();
    let (names, left, failed) = (p.refused.lock().unwrap(), p.left.lock().unwrap(), p.failed.lock().unwrap());
    // A No in Windows' own question (a file too big for the Recycle Bin, #432): only cancelled.
    let kept: Vec<_> = p.not_replaced.lock().unwrap().iter().filter(|(_, _, (_, detail))| !crate::fault::cancelled(detail)).cloned().collect();
    let empty = p.kept_empty.lock().unwrap();
    let empty: &[String] = if cut { &empty } else { &[] };
    // Not beside others left out, which the one count would take in.
    let alone = names.is_empty() && kept.is_empty() && p.never_tried.load(Ordering::Relaxed) == 0;
    let (count, lines, rest, others) = alone.then(|| one_count(i18n, cut, r, p, &failed)).flatten().map_or((None, 0, Vec::new(), None), |(count, lines, rest, others)| (Some(count), lines, rest, others));
    if links.is_empty() && names.is_empty() && left.is_empty() && failed.is_empty() && kept.is_empty() && empty.is_empty() && count.is_none() {
        return None;
    }
    // Each named from the folder pasted on (Piero, 23/12), its whole path in Copy.
    let [from, into] = p.tops.get().map_or(["", ""], |[from, into]| [from.as_str(), into.as_str()]);
    let named = |paths: &[String]| paths.iter().map(|path| Entry::below(from, path)).collect::<Vec<_>>();
    let failing = |top: &str, path: &str, why: String, (id, detail): &source::Error| Entry { why, whole: Some(format!("{path}: {}", past_name(source::name(path), &i18n.error(id, detail)).replace('\n', " "))), ..Entry::below(top, path) };
    // Not replaced (#377): the file there, and why; the whole sentence in Copy.
    let (changed, kept): (Vec<_>, Vec<_>) = kept.iter().partition(|(_, _, e)| e.0 == crate::replace::seen::CHANGED);
    let kept = kept.iter().map(|(_, dest, e)| failing(into, dest, i18n.why_under(e.0, e.1.split_once('\u{1}').map_or(e.1.as_str(), |(_, raw)| raw)), e));
    // Changed since the answer (INCSOS): the sentence of a save, from after the name it begins with.
    let after_name = |(id, name): &source::Error| {
        let said = i18n.error(id, name);
        said.split_once(name.as_str()).map_or(said.as_str(), |(_, rest)| rest).trim_start_matches(|c: char| !c.is_alphanumeric()).trim_end_matches('.').to_string()
    };
    let changed = changed.iter().map(|(_, dest, e)| failing(into, dest, after_name(e), e)).collect();
    let folder = failed.iter().any(|(path, _)| path.ends_with('/'));
    // No original stayed where it was when all of them went away (D437); `count` says it already.
    let failed_why = if count.is_some() || failed.iter().all(|(_, e)| source::is_gone(e)) { "" } else { "copy-failed-why" };
    // Of a file gone a phone gives only the path.
    let brief = |(id, detail): &source::Error| i18n.brief(id, detail).or_else(|| (*id == source::NOT_FOUND).then(|| i18n.t("fault-not-found-brief"))).unwrap_or_default();
    let failed = failed.iter().map(|(path, e)| failing(from, path, brief(e), e));
    let done = Done::of(p, cut);
    let why = done.why.filter(|_| done.kept == 0).and_then(|e| crate::ftp::stopped::kept(i18n, e));
    // Stopped by files that did not arrive whole, one after the other: those not even tried (D347).
    let untried = Some(p.never_tried.load(Ordering::Relaxed)).filter(|n| *n > 0);
    let untried = untried.map(|n| i18n.t_args(if cut { "move-stopped-not-whole" } else { "copy-stopped-not-whole" }, &[("n", &n.to_string())]));
    let listed = count.is_some();
    // Beside files copied and not moved ("2 files not moved" over them), those not even copied.
    let failed = Part::of(i18n, failed_heading(cut && done.kept == 0, folder), failed_why, failed.collect()).because(untried).because(others).followed(named(&rest)).counting(count, lines);
    let mut parts = vec![
        links_part(i18n, cut, p, named(&links)),
        Part::of(i18n, if cut { "move-name-refused-heading" } else { "name-refused-heading" }, "name-refused-why", named(&names)),
        Part::of(i18n, "move-left-heading", "move-left-why", named(&left)),
        Part::of(i18n, "transfer-empty-heading", "transfer-empty-why", named(empty)).because(why),
        Part::of(i18n, "not-replaced-heading", "not-replaced-why", kept.collect()),
    ];
    // The one count follows what was done; the files not replaced come last.
    parts.insert(if listed { 0 } else { parts.len() - 1 }, failed);
    parts.push(Part::of(i18n, "not-replaced-heading", "copy-failed-why", changed));
    // On top what the copy says without a list: done (#356), or stopped (audit F.6 (b)).
    let to = in_folder(to, |dir| match r {
        Ok(()) => ended_lines(i18n, &done, dir),
        Err(e) => stopped_lines(i18n, cut, dir, e, p, listed),
    });
    let told = told(i18n, i18n.t(end_title(r, cut, true, nothing_arrived(p))), [&to[0], &to[1]], parts);
    Some(if links.is_empty() { told } else { with_guide(i18n, told, "help:copy-move") })
}

/// The heading of what was not copied, with why. `moved`: of a move that says no files copied and not
/// moved ("2 files not moved" over them; beside those, these are not even copied), then naming the
/// folders, if one is among them (`folder`; D331 of 24/12).
fn failed_heading(moved: bool, folder: bool) -> &'static str {
    match (moved, folder) {
        (false, _) => "copy-failed-heading",
        (true, false) => "move-failed-heading",
        (true, true) => "move-failed-heading-folders",
    }
}

/// A copy or a move lasting at least this long says when it ends (`tell_transfer`).
const LONG_JOB: std::time::Duration = std::time::Duration::from_secs(10);

/// What a copy that worked did, for its end message (`ended_lines`).
#[derive(Clone, Copy, Default)]
pub(crate) struct Done<'a> {
    pub(crate) cut: bool,
    /// Files copied or moved; not the folders moved whole, nor those of `kept`.
    pub(crate) files: usize,
    /// Files a move copied without moving them: their folder stayed whole (`Progress::kept`).
    pub(crate) kept: usize,
    /// Why, when the server's listings were it (`Progress::kept_why`).
    pub(crate) why: Option<&'a source::Error>,
    /// Folders a move took whole, as a change of place (`transfer::renames`).
    pub(crate) folders: usize,
    /// Items answered Skip, their name already there.
    pub(crate) skipped: usize,
    /// Trash folders a copy left out (`Progress::trash_left`, CTN).
    pub(crate) trash: usize,
    pub(crate) bytes: u64,
    /// From the start of the paste, looking inside the folders included.
    pub(crate) secs: f64,
}

impl<'a> Done<'a> {
    pub(crate) fn of(p: &'a transfer::Progress, cut: bool) -> Self {
        let n = |a: &std::sync::atomic::AtomicUsize| a.load(Ordering::Relaxed);
        let (folders, kept) = (n(&p.folders_moved), if cut { n(&p.kept) } else { 0 });
        Done {
            cut,
            files: n(&p.files).saturating_sub(folders).saturating_sub(kept),
            kept,
            why: p.kept_why.get(),
            folders,
            skipped: n(&p.skipped),
            trash: p.trash_left.lock().unwrap().len(),
            bytes: p.done.load(Ordering::Relaxed),
            secs: p.begun.get().map_or(0.0, |t| t.elapsed().as_secs_f64()),
        }
    }
}

/// The end of a copy that worked into `dir` (Markdown already), a paragraph for each thing, as every
/// window at the end of a work (FINOP: they were all in one, the numbers among the problems). What
/// was done: how many files and folders went there ("To" and the folder when none was counted; the
/// files only copied when a move moved none). How much in how long, how fast on average (Piero,
/// 25/11), from a second and a byte on. The files of a move copied but not moved (audit F.8 of
/// 27/11), and why on FTP (NOMSP). The items skipped and the trash folders a copy left out (CTN).
pub(crate) fn ended_lines(i18n: &crate::i18n::I18n, d: &Done, dir: &str) -> String {
    let n = |v: usize| v.to_string();
    let went = |id: &str, v: usize| i18n.t_args(id, &[("n", &n(v)), ("dir", dir)]);
    let mut blocks = vec![match (d.files, d.folders) {
        (0, 0) if d.kept > 0 => went("transfer-files-copied", d.kept),
        (0, 0) => i18n.t_args("transfer-to", &[("dir", dir)]),
        (f, 0) => went(if d.cut { "transfer-files-moved" } else { "transfer-files-copied" }, f),
        (0, g) => went("transfer-folders-moved", g),
        (f, g) => i18n.t_args("transfer-files-folders-moved", &[("files", &n(f)), ("folders", &n(g)), ("dir", dir)]),
    }];
    if d.bytes > 0 && d.secs >= 1.0 {
        blocks.push(i18n.t_args("transfer-summary", &[
            ("size", &crate::human::size(i18n, d.bytes)),
            ("time", &crate::human::human_time(i18n, d.secs.round() as u64)),
            ("speed", &crate::human::size(i18n, (d.bytes as f64 / d.secs) as u64)),
        ]));
    }
    let counted = |id: &str, v: usize| i18n.t_args(id, &[("n", &n(v))]);
    blocks.extend(only_copied(i18n, d));
    let left: Vec<String> = [("transfer-skipped", d.skipped), ("transfer-trash-skipped", d.trash)].into_iter().filter(|(_, v)| *v > 0).map(|(id, v)| counted(id, v)).collect();
    if !left.is_empty() {
        blocks.push(left.join("\n"));
    }
    blocks.join("\n\n")
}

/// The files of a move copied but not moved, under their heading, and why on FTP (NOMSP); `None`
/// when there is none.
fn only_copied(i18n: &crate::i18n::I18n, d: &Done) -> Option<String> {
    let counted = |id: &str| i18n.t_args(id, &[("n", &d.kept.to_string())]);
    let heading = (d.kept > 0).then(|| format!("**{}**", md(&counted("transfer-kept-heading"))))?;
    let why = d.why.and_then(|e| crate::ftp::stopped::kept(i18n, e));
    Some([heading, counted("transfer-kept-why")].into_iter().chain(why).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use crate::save_dialogs::{md, plain};
    use crate::source::Error;

    /// The item `to` that arrived, as a paste writes it down.
    fn arrived(to: &str) -> crate::file_undo::Did {
        crate::file_undo::Did::Item { from: to.to_string(), to: to.to_string() }
    }

    /// The end of a copy (`cut`: a move) that ended as `r`, with links left out, names refused,
    /// items left by a move and files not read. Links and items left are found only below a
    /// folder, which arrived then.
    fn end(lang: &str, cut: bool, to: &str, r: Result<(), Error>, [links, refused, left]: [&[&str]; 3], failed: &[(&str, Error)]) -> Option<crate::save_dialogs::Notice> {
        let p = crate::transfer::Progress::default();
        let all = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        (*p.links_skipped.lock().unwrap(), *p.refused.lock().unwrap(), *p.left.lock().unwrap()) = (all(links), all(refused), all(left));
        *p.failed.lock().unwrap() = failed.iter().map(|(path, e)| (path.to_string(), e.clone())).collect();
        if !links.is_empty() || !left.is_empty() {
            p.did.lock().unwrap().push(arrived("made-up/"));
        }
        super::transfer_notice(&crate::i18n::I18n::new(lang), cut, [to; 2], &r, &p)
    }

    /// The files a copy could not read (L17 of 2026-11-21): the title says the whole, the heading
    /// counts them, in the singular and the plural; each in its line with why in a few words
    /// when it is known, the name alone otherwise; Copy has the whole sentences, with the
    /// server's answer.
    #[test]
    fn failed_files_told() {
        let cut = |name: &str| (crate::fault::SERVER_CUT, format!("{name}\u{1}550 read error"));
        let one = end("it", false, "/arrivo/", Ok(()), [&[], &[], &[]], &[("album/b.jpg", cut("b.jpg"))]).unwrap();
        assert_eq!(one.title, "Nessun file copiato");
        assert!(one.warning && one.help.is_none());
        assert_eq!(plain(&one.text), "In /arrivo/\n\n1 elemento non copiato\n- album/b.jpg: il server ha smesso di inviarlo prima della fine\n\nL'originale è rimasto dov'era.");
        assert_eq!(one.copy.as_deref(), Some("In /arrivo/\n\n1 elemento non copiato\n- album/b.jpg: Il server ha smesso di inviare \"b.jpg\" prima della fine. (550 read error)\n\nL'originale è rimasto dov'era."));
        let two = end("en", true, "/in/", Ok(()), [&[], &[], &[]], &[("a/c.jpg", ("error-detail", "timeout".into())), ("a/b.jpg", cut("b.jpg"))]).unwrap();
        assert_eq!(two.title, "No file moved");
        assert_eq!(plain(&two.text), "To /in/\n\n2 files not moved\n- a/b.jpg: the server stopped sending it before the end\n- a/c.jpg\n\nThe originals stayed where they were.");
        assert!(two.copy.unwrap().contains("\n- a/c.jpg: timeout\n\n"));
        // The disk pulled out (27/12): the name once, in Copy too.
        let raw = format!("write, context: {{ path: c.jpg }} => made up (os error {})", if cfg!(windows) { 433 } else { 19 });
        for (lang, why) in [("en", "the disk was disconnected"), ("it", "il disco è stato scollegato")] {
            let gone = end(lang, false, "/in/", Ok(()), [&[], &[], &[]], &[("a/c.jpg", ("error-detail", raw.clone()))]).unwrap();
            let (text, copy) = (plain(&gone.text), gone.copy.unwrap());
            assert!(text.contains(&format!("\n- a/c.jpg: {why}\n")) && copy.contains(&format!("\n- a/c.jpg: {why}.\n")), "{lang}: {text}\n{copy}");
        }
        // Not made by a phone that gives no reason (24/12): in the same list, not among the names.
        let phone = |lang| end(lang, false, "/in/", Ok(()), [&[], &[], &[]], &[("a/b.jpg", (crate::mtp::UNEXPLAINED, "b.jpg".into()))]).unwrap();
        assert_eq!(plain(&phone("it").text), "In /in/\n\n1 elemento non copiato\n- a/b.jpg: il telefono non l'ha creato e non dice perché\n\nL'originale è rimasto dov'era.");
        assert!(phone("en").copy.unwrap().contains("- a/b.jpg: The phone did not create \"b.jpg\" and gives no reason. Try another name or another folder.\n"));
        // In a move the heading names the folders, if there are any (D331).
        let heading = |lang, paths: &[&str]| {
            let failed: Vec<_> = paths.iter().map(|path| (*path, (crate::mtp::UNEXPLAINED, "made up".to_string()))).collect();
            let text = plain(&end(lang, true, "/in/", Ok(()), [&[], &[], &[]], &failed).unwrap().text);
            text.lines().nth(2).unwrap().to_string()
        };
        for (paths, it, en) in [
            (&["a.jpg"][..], "1 file non spostato", "1 file not moved"),
            (&["a.jpg", "b.jpg"], "2 file non spostati", "2 files not moved"),
            (&["trip/"], "1 cartella non spostata", "1 folder not moved"),
            (&["trip/", "album/"], "2 tra file e cartelle non spostati", "2 files and folders not moved"),
            (&["a.jpg", "trip/"], "2 tra file e cartelle non spostati", "2 files and folders not moved"),
        ] {
            assert_eq!((heading("it", paths), heading("en", paths)), (it.to_string(), en.to_string()), "{paths:?}");
        }
    }

    /// #454: "No file copied" (or moved) only when nothing at all arrived; "partly" with one file, a
    /// folder moved whole, an empty folder made, a sidecar alone, or files
    /// a move only copied; a copy stopped by an error keeps its title. Made-up counts and names.
    #[test]
    fn the_title_when_nothing_arrived() {
        let title = |lang: &str, cut: bool, r: &Result<(), Error>, set: &dyn Fn(&crate::transfer::Progress)| {
            let p = crate::transfer::Progress::default();
            p.failed.lock().unwrap().push(("a/b.jpg".into(), ("error-detail", "made up".into())));
            set(&p);
            super::transfer_notice(&crate::i18n::I18n::new(lang), cut, ["/to/"; 2], r, &p).unwrap().title
        };
        let stopped: Result<(), Error> = Err(("error-detail", "made up".into()));
        for (lang, cut, none, partly, stop) in [
            ("en", false, "No file copied", "Partly copied", "Copy stopped"),
            ("en", true, "No file moved", "Partly moved", "Move stopped"),
            ("it", false, "Nessun file copiato", "Copiato in parte", "Copia interrotta"),
            ("it", true, "Nessun file spostato", "Spostato in parte", "Spostamento interrotto"),
        ] {
            assert_eq!(title(lang, cut, &Ok(()), &|_| {}), none);
            // Two answered Skip, and the one asked for not read.
            assert_eq!(title(lang, cut, &Ok(()), &|p| p.skipped.store(2, Ordering::Relaxed)), none);
            assert_eq!(title(lang, cut, &Ok(()), &|p| p.files.store(1, Ordering::Relaxed)), partly);
            assert_eq!(title(lang, cut, &Ok(()), &|p| p.did.lock().unwrap().push(arrived("empty/"))), partly);
            assert_eq!(title(lang, cut, &Ok(()), &|p| p.did.lock().unwrap().push(arrived("c.xmp"))), partly);
            assert_eq!(title(lang, cut, &stopped, &|_| {}), stop);
        }
        let whole = |p: &crate::transfer::Progress| [&p.files, &p.folders_moved].iter().for_each(|n| n.store(1, Ordering::Relaxed));
        assert_eq!(title("en", true, &Ok(()), &whole), "Partly moved", "a folder moved whole");
        let kept = |p: &crate::transfer::Progress| [&p.files, &p.kept].iter().for_each(|n| n.store(2, Ordering::Relaxed));
        assert_eq!(title("en", true, &Ok(()), &kept), "Partly moved", "files copied, not moved");
    }

    /// #454, with true copies and moves from a server to a folder here: a name left out, a file not
    /// read (listed, not there), an empty folder. A folder made here counts as arrived; one
    /// that was there already does not.
    #[test]
    fn the_title_of_pastes_that_brought_nothing() {
        use std::collections::HashMap;
        use crate::audit_family_1::fake_ftp;
        use crate::source::Store;
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let cases: [(&[&str], bool, bool); 6] = [
            // What is pasted, whether its folder is there already, whether something arrives.
            (&["refused/x\\y.jpg"], false, false),
            (&["unread/"], true, false),
            (&["unread/"], false, true),
            (&["refused/"], false, true),
            (&["empty/", "refused/x\\y.jpg"], false, true),
            (&["some/"], true, true),
        ];
        for (i, (paths, there, some)) in cases.into_iter().enumerate() {
            // A move onto a folder of the same name, from FTP, stops first (`error-move-not-told`).
            for cut in [false, true].into_iter().filter(|cut| !(*cut && there)) {
                let dir = std::env::temp_dir().join(format!("eyecansee-nothing-{}-{i}-{cut}", std::process::id()));
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(dir.join("pc")).unwrap();
                if there {
                    std::fs::create_dir_all(dir.join("pc").join(paths[0])).unwrap();
                }
                let mut tree = fake_ftp::Tree::default();
                tree.folder("/refused", &[("x\\y.jpg", b"x")]);
                tree.folder("/unread", &[("b.jpg", b"b")]);
                tree.folder("/some", &[("a.jpg", b"a"), ("b.jpg", b"b")]);
                tree.folder("/empty", &[]);
                tree.files.retain(|path, _| !path.ends_with("/b.jpg"));
                let (target, _tree) = fake_ftp::start(tree);
                let from = Store::Ftp(crate::ftp::Server::shared(target));
                let to = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
                let clip = crate::transfer::Clip { op: from, base: "ftp://tester@127.0.0.1/".into(), paths: paths.iter().map(|p| p.to_string()).collect(), cut, text: String::new() };
                let p = crate::transfer::Progress::default();
                let (_, r) = runtime.block_on(crate::transfer::run(&clip, &to, "/", "pc/", &HashMap::new(), &p));
                let _ = std::fs::remove_dir_all(&dir);
                assert!(r.is_ok(), "{paths:?} cut {cut}: {r:?}");
                let title = super::transfer_notice(&crate::i18n::I18n::new("en"), cut, ["/pc/"; 2], &r, &p).unwrap().title;
                let want = match (some, cut) {
                    (true, false) => "Partly copied",
                    (true, true) => "Partly moved",
                    (false, false) => "No file copied",
                    (false, true) => "No file moved",
                };
                assert_eq!(title, want, "{paths:?} there {there}");
            }
        }
    }

    /// Piero, 23/12 (P235: the window did not read well), with a true copy from a server: the folder
    /// of arrival by its name, and a file not copied from the folder pasted on; Copy has both whole.
    /// The files not moved say so. Made-up names.
    #[test]
    fn short_in_the_window_and_whole_in_copy() {
        use crate::audit_family_1::fake_ftp;
        use crate::source::Store;
        let dir = std::env::temp_dir().join(format!("eyecansee-short-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pc/Arrivo")).unwrap();
        let mut tree = fake_ftp::Tree::default();
        tree.folder("/foto/viaggio", &[("a.jpg", b"a"), ("b.jpg", b"b")]);
        tree.files.retain(|path, _| !path.ends_with("/b.jpg"));
        let (target, _tree) = fake_ftp::start(tree);
        let from = Store::Ftp(crate::ftp::Server::shared(target));
        let to = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let clip = crate::transfer::Clip { op: from, base: "ftp://tester@127.0.0.1/".into(), paths: vec!["foto/viaggio/".into()], cut: false, text: String::new() };
        let mut p = crate::transfer::Progress::default();
        let (_, r) = tokio::runtime::Runtime::new().unwrap().block_on(crate::transfer::run(&clip, &to, "/", "pc/Arrivo/", &std::collections::HashMap::new(), &p));
        p.begun = std::sync::OnceLock::new();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(r.is_ok(), "{r:?}");
        let it = crate::i18n::I18n::new("it");
        let n = super::transfer_notice(&it, false, ["Arrivo", "/pc/Arrivo/"], &r, &p).unwrap();
        let text = plain(&n.text);
        assert!(text.starts_with("1 file copiato in Arrivo.\n\n1 elemento non copiato\n- viaggio/b.jpg") && !text.contains("foto/"), "{text}");
        let copy = n.copy.unwrap();
        assert!(copy.starts_with("1 file copiato in /pc/Arrivo/.\n\n1 elemento non copiato\n- foto/viaggio/b.jpg: "), "{copy}");
        let moved = plain(&super::transfer_notice(&it, true, ["Arrivo", "/pc/Arrivo/"], &r, &p).unwrap().text);
        assert!(moved.contains("\n\n1 file non spostato\n- viaggio/b.jpg"), "{moved}");
        // The windows with no list too.
        let quiet = super::quiet_copy(&it, false, ["Arrivo", "/pc/Arrivo/"], &Ok(()), &p);
        assert_eq!((plain(&quiet.text).as_str(), quiet.copy.as_str()), ("1 file copiato in Arrivo.", "1 file copiato in /pc/Arrivo/."));
    }

    /// A move that copied two files without moving them and could not read a third: two headings that
    /// differ ("2 files not moved" stood twice, for two things). Made-up names.
    #[test]
    fn a_move_never_says_the_same_heading_twice() {
        for (lang, kept, failed) in [("it", "\n\n2 file non spostati\nSono stati copiati", "\n\n2 elementi non copiati\n- a.jpg"), ("en", "\n\n2 files not moved\nThey were copied", "\n\n2 items not copied\n- a.jpg")] {
            let p = crate::transfer::Progress::default();
            p.files.store(3, Ordering::Relaxed);
            p.kept.store(2, Ordering::Relaxed);
            *p.failed.lock().unwrap() = ["a.jpg", "b.jpg"].map(|n| (n.to_string(), ("error-detail", "made up".to_string()))).into();
            let text = plain(&super::transfer_notice(&crate::i18n::I18n::new(lang), true, ["To", "/to/"], &Ok(()), &p).unwrap().text);
            assert!(text.contains(kept) && text.contains(failed), "{text}");
        }
    }

    /// Audit 2.30: a file left out because the FTP server stopped answering while it was read
    /// (`error-server-silent`) is named in the list, and Copy has the whole sentence after its
    /// path, in the user's language.
    #[test]
    fn a_file_of_a_silent_server_told() {
        let silent = (crate::source::SILENT, "nas.example".to_string());
        let n = end("it", false, "/arrivo/", Ok(()), [&[], &[], &[]], &[("album/b.jpg", silent)]).unwrap();
        assert!(plain(&n.text).contains("\n- album/b.jpg\n"), "{}", plain(&n.text));
        let copy = n.copy.unwrap();
        assert!(copy.ends_with("\n- album/b.jpg: Il server nas.example non risponde: controlla che sia acceso e raggiungibile, poi riprova.\n\nL'originale è rimasto dov'era."), "{copy}");
    }

    /// FTPVUO (23/12): an empty folder a move copied but left on the server, not told from a link,
    /// named, with why; in the plural too. With files that stayed as well, why is said once, under
    /// them. A copy says nothing of it.
    #[test]
    fn empty_folders_that_stayed_told() {
        let told = |lang: &str, cut: bool, names: &[&str], kept: usize| {
            let p = crate::transfer::Progress::default();
            *p.kept_empty.lock().unwrap() = names.iter().map(|n| n.to_string()).collect();
            // Made here, as the paste writes it down.
            p.did.lock().unwrap().extend(names.iter().map(|n| arrived(n)));
            p.files.store(kept, Ordering::Relaxed);
            p.kept.store(kept, Ordering::Relaxed);
            p.kept_why.set((crate::ftp::stopped::FOLDER, "empty".into())).unwrap();
            super::transfer_notice(&crate::i18n::I18n::new(lang), cut, ["/in/"; 2], &Ok(()), &p)
        };
        let why = "Motivo: il server non dice se empty è una cartella o un collegamento a un'altra cartella, quindi EyeCanSee non la elimina.";
        let one = told("it", true, &["empty"], 0).unwrap();
        assert_eq!((one.title.as_str(), one.warning), ("Spostato in parte", true));
        assert_eq!(plain(&one.text), format!("In /in/\n\n1 cartella vuota non spostata\n- empty\n\nÈ stata copiata, ma l'originale è rimasto dov'era.\n{why}"));
        assert_eq!(one.copy.as_deref(), Some(plain(&one.text).as_str()));
        let two = plain(&told("en", true, &["b/empty", "a/empty"], 0).unwrap().text);
        assert!(two.starts_with("To /in/\n\n2 empty folders not moved\n- a/empty\n- b/empty\n\nThey were copied, but the originals stayed where they were.\nReason: "), "{two}");
        let both = plain(&told("it", true, &["empty"], 3).unwrap().text);
        assert_eq!(both.matches("Motivo:").count(), 1, "{both}");
        assert!(both.contains("3 file non spostati\n") && both.ends_with("\n- empty\n\nÈ stata copiata, ma l'originale è rimasto dov'era."), "{both}");
        assert!(told("it", false, &["empty"], 0).is_none());
    }

    /// #377 (Piero, 30/11): the files a paste did not replace because the trash refused the file
    /// there, under a heading of their own with the system's words; the copy itself worked.
    #[test]
    fn files_not_replaced_told() {
        for (lang, title, heading) in [("en", "No file copied", "1 file not replaced"), ("it", "Nessun file copiato", "1 file non sostituito")] {
            let p = crate::transfer::Progress::default();
            p.not_replaced.lock().unwrap().push(("a/x.jpg".into(), "b/x.jpg".into(), (crate::fault::REPLACED_TRASH, "x.jpg\u{1}Permission denied".into())));
            let n = super::transfer_notice(&crate::i18n::I18n::new(lang), false, ["/b/"; 2], &Ok(()), &p).unwrap();
            assert_eq!(n.title, title);
            let text = plain(&n.text);
            assert!(n.warning && text.contains(heading) && text.contains("- b/x.jpg: Permission denied"), "{text}");
            assert!(n.copy.unwrap().contains("b/x.jpg: \"x.jpg\""), "the whole sentence in Copy");
        }
    }

    /// INCSOS: a file there changed after the answer, and not replaced: under the same heading, never
    /// with the words of the trash, which has nothing to do with it; beside one the trash refused,
    /// each with its own sentence.
    #[test]
    fn files_changed_and_not_replaced_told() {
        for (lang, why, stayed, trash) in [
            ("en", "- b/x.jpg: has changed in the meantime: nothing was saved", "The original stayed where it was.", "trash"),
            ("it", "- b/x.jpg: nel frattempo è cambiato: non è stato salvato niente", "L'originale è rimasto dov'era.", "cestino"),
        ] {
            let p = crate::transfer::Progress::default();
            p.not_replaced.lock().unwrap().push(("a/x.jpg".into(), "b/x.jpg".into(), ("save-changed-meanwhile", "x.jpg".into())));
            let told = || super::transfer_notice(&crate::i18n::I18n::new(lang), false, ["/b/"; 2], &Ok(()), &p).unwrap();
            // In Copy the whole sentence, which begins with the name.
            let (text, copy) = (plain(&told().text), told().copy.unwrap());
            assert!(copy.contains("b/x.jpg: x.jpg "), "{copy}");
            for said in [&text, &copy.replace("b/x.jpg: x.jpg ", "b/x.jpg: ")] {
                assert!(said.contains(why) && said.contains(stayed) && !said.contains(trash), "{said}");
            }
            p.not_replaced.lock().unwrap().push(("a/y.jpg".into(), "b/y.jpg".into(), (crate::fault::REPLACED_TRASH, "y.jpg\u{1}Permission denied".into())));
            let text = plain(&told().text);
            assert!(text.contains(why) && text.contains("- b/y.jpg: Permission denied") && text.matches(trash).count() == 1, "{text}");
        }
    }

    /// D458: why the trash of Linux refused it, in words, in the list and in Copy.
    #[cfg(target_os = "linux")]
    #[test]
    fn files_not_replaced_told_in_words() {
        let raw = ::trash::Error::FileSystem { path: "/made-up/x.jpg".into(), source: std::io::Error::from_raw_os_error(28) };
        for (lang, why) in [("en", "no space left on the disk"), ("it", "sul disco non c'è più spazio")] {
            let p = crate::transfer::Progress::default();
            p.not_replaced.lock().unwrap().push(("a/x.jpg".into(), "b/x.jpg".into(), (crate::fault::REPLACED_TRASH, format!("x.jpg\u{1}{raw}"))));
            let n = super::transfer_notice(&crate::i18n::I18n::new(lang), false, ["/b/"; 2], &Ok(()), &p).unwrap();
            let (text, copy) = (plain(&n.text), n.copy.unwrap());
            assert!(text.contains(&format!("- b/x.jpg: {why}")) && copy.contains(why), "{text}\n{copy}");
            assert!(!text.contains("Os {") && !copy.contains("Os {"), "{text}\n{copy}");
        }
    }

    /// D458: a refusal of the trash that nothing says in words: the name alone under the heading, which
    /// says that it could not go to the trash, and the whole sentence in Copy.
    #[test]
    fn files_not_replaced_without_words() {
        for raw in crate::fault::tests::trash_unsaid_texts() {
            for (lang, heading) in [("en", "1 file not replaced"), ("it", "1 file non sostituito")] {
                let p = crate::transfer::Progress::default();
                p.not_replaced.lock().unwrap().push(("a/x.jpg".into(), "b/x.jpg".into(), (crate::fault::REPLACED_TRASH, format!("x.jpg\u{1}{raw}"))));
                let n = super::transfer_notice(&crate::i18n::I18n::new(lang), false, ["/b/"; 2], &Ok(()), &p).unwrap();
                let (text, copy) = (plain(&n.text), n.copy.unwrap());
                assert!(text.contains(&format!("{heading}\n")) && text.lines().any(|l| l == "- b/x.jpg"), "{text}");
                assert!(copy.contains("b/x.jpg: \"x.jpg\"") && !copy.contains("made-up") && !copy.contains("operation"), "{copy}");
            }
        }
        // What Windows says of an HRESULT that is not known: as before.
        for raw in crate::fault::tests::trash_hresult_texts() {
            let p = crate::transfer::Progress::default();
            p.not_replaced.lock().unwrap().push(("a/x.jpg".into(), "b/x.jpg".into(), (crate::fault::REPLACED_TRASH, format!("x.jpg\u{1}{raw}"))));
            let n = super::transfer_notice(&crate::i18n::I18n::new("it"), false, ["/b/"; 2], &Ok(()), &p).unwrap();
            let (text, copy) = (plain(&n.text), n.copy.unwrap());
            assert!(text.contains(&format!("- b/x.jpg: {raw}")) && copy.contains(&format!("({raw})")), "{text}\n{copy}");
        }
    }

    /// #432: a file there that the paste did not replace because the user said No to Windows'
    /// question (too big for the Recycle Bin): only cancelled, not said with the raw error of the
    /// `trash` crate; with nothing else to say, no message.
    #[test]
    fn file_kept_by_a_no_in_windows_unsaid() {
        let raw = format!("x.jpg\u{1}{}", r#"Error during a `trash` operation: Os { code: -2144927744, description: "windows error: C:\\b\\x.jpg: the operation was cancelled (0x80270000)" }"#);
        let p = crate::transfer::Progress::default();
        p.not_replaced.lock().unwrap().push(("a/x.jpg".into(), "b/x.jpg".into(), (crate::fault::REPLACED_TRASH, raw)));
        assert!(super::transfer_notice(&crate::i18n::I18n::new("en"), false, ["/b/"; 2], &Ok(()), &p).is_none());
        // With another file not replaced, only that one is said.
        p.not_replaced.lock().unwrap().push(("a/y.jpg".into(), "b/y.jpg".into(), (crate::fault::REPLACED_TRASH, "y.jpg\u{1}Permission denied".into())));
        let text = plain(&super::transfer_notice(&crate::i18n::I18n::new("en"), false, ["/b/"; 2], &Ok(()), &p).unwrap().text);
        assert!(text.contains("1 file not replaced") && text.contains("b/y.jpg") && !text.contains("x.jpg"), "{text}");
    }

    /// The end of a copy that left links to folders out (#183; L17 of 2026-11-21: it was the copy
    /// box staying, without Copy): a message as the others, the links counted in the heading and
    /// named in their order, why in a sentence, and at the end that the guide says more, with
    /// the page F1 opens; a move and the plural; the folder as it is, also with what Markdown
    /// would take for its own, and Copy gives it back plain; no password shown.
    #[test]
    fn links_left_out_told() {
        let one = end("it", false, "/home/p/arrivo/", Ok(()), [&["collegamenti/self"], &[], &[]], &[]).unwrap();
        assert_eq!(one.title, "Copiato in parte");
        let said = "In /home/p/arrivo/\n\n1 collegamento a una cartella saltato\n- collegamenti/self\n\nI collegamenti a cartelle non vengono copiati in due casi: su un server FTP, e quando portano all'interno delle cartelle che stai copiando.\n\nAltro nella guida (F1).";
        assert_eq!(plain(&one.text), said);
        assert!(one.text.starts_with(&format!("In **{}**\n\n**1 collegamento a una cartella saltato**\n", md("/home/p/arrivo/"))), "{}", one.text);
        assert!(one.warning && one.save_as.is_none());
        assert_eq!(one.help, Some("help:copy-move"));
        assert_eq!(one.copy.as_deref(), Some(said));
        let links: Vec<String> = (1..=12).rev().map(|i| format!("a/link_{i}")).collect();
        let links: Vec<&str> = links.iter().map(String::as_str).collect();
        let odd = "/p/a*b `c` **d**\\e/";
        let moved = end("en", true, odd, Ok(()), [&links, &[], &[]], &[]).unwrap();
        assert_eq!(moved.title, "Partly moved");
        let start = "12 links to folders skipped\n- a/link_1\n- a/link_2\n";
        let last = "\n\nLinks to folders stay where they were, with the folder that holds them, in two cases: on an FTP server, and when they lead back into the folders being moved.\n\nMore in the guide (F1).";
        assert!(plain(&moved.text).starts_with(&format!("To {odd}\n\n{start}")), "{}", moved.text);
        assert!(plain(&moved.text).ends_with(&format!("\n- a/link_10\n- and 2 more{last}")) && moved.text.matches("\n- ").count() == 11, "{}", moved.text);
        let copy = moved.copy.unwrap();
        assert!(copy.starts_with(&format!("To {odd}\n\n{start}")) && copy.ends_with(&format!("\n- a/link_11\n- a/link_12{last}")) && !copy.contains("more\n"), "{copy}");
        let server = end("it", false, "ftp://u:secret@host/in/", Ok(()), [&links, &[], &[]], &[]).unwrap();
        assert!(server.text.starts_with(&format!("In **{}**\n", md("ftp://u:***@host/in/"))) && !server.copy.unwrap().contains("secret"), "{}", server.text);
        assert!(plain(&end("it", true, "/a/", Ok(()), [&links, &[], &[]], &[]).unwrap().text).contains("\n- e altri 2\n\nI collegamenti a cartelle restano dov'erano, con la cartella che li contiene, in due casi: su un server FTP, e quando portano all'interno delle cartelle che stai spostando.\n"));
    }

    /// Audit 30/12 L30.4 (D542): the links of this computer that lead out of the folder, as walked: said with their own words.
    #[cfg(unix)]
    #[test]
    fn links_out_of_the_folder_told() {
        let dir = std::env::temp_dir().join(format!("eyecansee-links-told-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("album")).unwrap();
        std::fs::write(dir.join("out.jpg"), "made up").unwrap();
        std::os::unix::fs::symlink("../out.jpg", dir.join("album/far.jpg")).unwrap();
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let p = crate::transfer::Progress::default();
        let walked = tokio::runtime::Runtime::new().unwrap().block_on(op.walk("album/", &p));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(walked, Ok(Vec::new()));
        let told = |lang: &str, cut: bool, said: &str| {
            let text = plain(&super::transfer_notice(&crate::i18n::I18n::new(lang), cut, ["/to/"; 2], &Ok(()), &p).unwrap().text);
            assert!(text.contains(said), "{lang}, move {cut}: {text}");
        };
        // R07.2: of one link, as of one.
        told("en", false, "1 link skipped\n- album/far.jpg\n\nIt leads out of the folder being copied, so it is not copied.");
        told("en", true, "1 link skipped\n- album/far.jpg\n\nIt leads out of the folder being moved, so it stays where it was, with the folder that holds it.");
        told("it", false, "1 collegamento saltato\n- album/far.jpg\n\nPorta fuori dalla cartella che stai copiando, quindi non viene copiato.");
        told("it", true, "1 collegamento saltato\n- album/far.jpg\n\nPorta fuori dalla cartella che stai spostando, quindi resta dov'era, con la cartella che lo contiene.");
        p.links_skipped.lock().unwrap().push("album/more.jpg".into());
        told("en", false, "2 links skipped\n- album/far.jpg\n- album/more.jpg\n\nThey lead out of the folder being copied, so they are not copied.");
        told("en", true, "\n\nThey lead out of the folder being moved, so they stay where they were, with the folder that holds them.");
        told("it", false, "2 collegamenti saltati\n- album/far.jpg\n- album/more.jpg\n\nPortano fuori dalla cartella che stai copiando, quindi non vengono copiati.");
        told("it", true, "\n\nPortano fuori dalla cartella che stai spostando, quindi restano dov'erano, con la cartella che li contiene.");
    }

    /// What the end of a copy says (`transfer_notice`). Nothing to say, or cancelled: no window,
    /// the copy box just goes. Links only when the copy worked (the log has them otherwise); the
    /// names left out and the files not read after an error too, under a title that says it
    /// stopped. All in one window, each part under its heading, the links first.
    #[test]
    fn end_of_a_copy_in_one_message() {
        let (cancelled, stopped): (Result<(), Error>, Result<(), Error>) = (Err(("error-cancelled", String::new())), Err(("error-too-deep", "a/".to_string())));
        let nothing: [&[&str]; 3] = [&[], &[], &[]];
        assert!(end("it", false, "/arrivo/", Ok(()), nothing, &[]).is_none() && end("it", true, "/arrivo/", Ok(()), nothing, &[]).is_none());
        assert!(end("it", false, "/arrivo/", stopped.clone(), nothing, &[]).is_none() && end("it", false, "/arrivo/", cancelled.clone(), nothing, &[]).is_none());
        let links: [&[&str]; 3] = [&["c/self"], &[], &[]];
        assert_eq!(end("it", false, "/arrivo/", Ok(()), links, &[]).map(|n| (n.title, n.help)), Some(("Copiato in parte".to_string(), Some("help:copy-move"))));
        assert_eq!(end("it", true, "/arrivo/", Ok(()), links, &[]).unwrap().title, "Spostato in parte");
        assert!(end("it", false, "/arrivo/", stopped.clone(), links, &[]).is_none() && end("it", false, "/arrivo/", cancelled.clone(), links, &[]).is_none());
        let (everything, failed): ([&[&str]; 3], _) = ([&["c/self"], &["c/a:b.jpg"], &["c/late.jpg"]], [("c/x.jpg", ("error-detail", "timeout".to_string()))]);
        let all = end("it", true, "/arrivo/", Ok(()), everything, &failed).unwrap();
        assert_eq!((all.title.as_str(), all.help, all.warning), ("Spostato in parte", Some("help:copy-move"), true));
        let blocks: Vec<String> = plain(&all.text).split("\n\n").map(str::to_string).collect();
        assert_eq!(blocks.len(), 10, "{}", all.text);
        assert_eq!(blocks[0], "In /arrivo/");
        assert_eq!(blocks[1], "1 collegamento a una cartella saltato\n- c/self");
        assert_eq!(blocks[3..5], ["1 elemento non spostato per il nome\n- c/a:b.jpg", "Il suo nome non si può usare: è rimasto dov'era."]);
        assert_eq!(blocks[5..7], ["1 elemento non spostato\n- c/late.jpg", "È arrivato durante lo spostamento, o qui non si vede: è rimasto dov'era, con la sua cartella."]);
        assert_eq!(blocks[7..9], ["1 file non spostato\n- c/x.jpg", "L'originale è rimasto dov'era."]);
        assert_eq!(blocks[9], "Altro nella guida (F1).");
        // Every heading in bold, and the folder (Piero, 28/11); nothing else.
        assert_eq!(all.text.matches("**").count(), 10, "{}", all.text);
        let copy = all.copy.unwrap();
        assert!(copy.starts_with("In /arrivo/\n\n1 collegamento") && copy.contains("\n\n1 elemento non spostato per il nome\n- c/a:b.jpg\n\nIl suo nome") && copy.ends_with("\n- c/x.jpg: timeout\n\nL'originale è rimasto dov'era.\n\nAltro nella guida (F1)."), "{copy}");
        // The copy stopped at an error (said in the error bar): the title says so, the links
        // are not said, the rest is.
        let after_error = end("it", false, "/arrivo/", stopped.clone(), everything, &failed).unwrap();
        assert_eq!((after_error.title.as_str(), after_error.help, after_error.warning), ("Copia interrotta", None, true));
        assert!(!after_error.text.contains("collegament") && !after_error.text.contains("guida") && plain(&after_error.text).contains("\n\n1 elemento non copiato\n"), "{}", after_error.text);
        assert_eq!(end("en", true, "/in/", stopped, everything, &failed).unwrap().title, "Move stopped");
        assert_eq!(end("en", false, "/in/", Err(("error-detail", "x".into())), everything, &failed).unwrap().title, "Copy stopped");
        assert!(end("it", false, "/arrivo/", cancelled, everything, &failed).is_none());
    }

    /// In the app (no screen): a copy that ends with nothing to say takes its box away and opens
    /// no window; one that left a link out opens the message in place of the box, F1 gives the
    /// page on copying while it is up, and Enter closes it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn copy_box_goes_and_the_message_comes() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("transfer_end::tests::copy_box_goes_and_the_message_comes") {
            return;
        }
        let mut h = Harness::new(&folder("copy-end", &["a.jpg"]));
        let end = |h: &mut Harness, links: &[&str]| {
            let p = std::sync::Arc::new(crate::transfer::Progress::default());
            p.links_skipped.lock().unwrap().extend(links.iter().map(|l| l.to_string()));
            // Their folder arrived.
            p.did.lock().unwrap().extend(links.iter().map(|_| arrived("collegamenti/")));
            h.app.transfer = Some((p, false, h.app.base.clone(), h.app.dir.clone()));
            h.frame(Vec::new());
            assert_eq!(h.app.help_spot(&h.ctx), "help:copy-move", "the copy box is up");
            h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), Ok(()))).unwrap();
            h.frame(Vec::new());
            h.frame(Vec::new());
            assert!(h.app.transfer.is_none(), "the copy box stays");
        };
        end(&mut h, &[]);
        assert!(h.app.notice.is_none() && h.app.error.is_none(), "a window after a copy with nothing to say");
        assert_ne!(h.app.help_spot(&h.ctx), "help:copy-move");
        end(&mut h, &["collegamenti/self"]);
        let n = h.app.notice.clone().expect("no message for the link left out");
        let said = format!("**{}**", md(&h.app.i18n.t_args("transfer-links-heading", &[("n", "1")])));
        assert!(n.warning && n.title == h.app.i18n.t("transfer-copied-partly") && n.text.contains(&said) && n.text.contains(&format!("\n- {}\n", md("collegamenti/self"))) && n.text.ends_with(&h.app.i18n.t("notice-guide")), "{}", n.text);
        assert_eq!(h.app.help_spot(&h.ctx), "help:copy-move");
        h.key(eframe::egui::Key::Enter);
        assert!(h.app.notice.is_none(), "Enter does not close the message");
    }

    /// FTPAVV: a move that left originals where they were (`Progress::kept`) says so however short,
    /// with the words a long one has, once; a short one whole, a copy and a cancelled move open no
    /// window. While a Convert runs it opens at once, as an end with a list, and Convert's end
    /// joins it. Made-up counts, no real file.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_short_move_that_left_originals_says_so() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("transfer_end::tests::a_short_move_that_left_originals_says_so") {
            return;
        }
        let mut h = Harness::new(&folder("move-kept", &["a.png"]));
        let end = |h: &mut Harness, cut: bool, kept: usize, secs: u64, r: Result<(), Error>| {
            let p = std::sync::Arc::new(crate::transfer::Progress::default());
            p.files.store(3, Ordering::Relaxed);
            p.kept.store(kept, Ordering::Relaxed);
            let _ = p.begun.set(std::time::Instant::now().checked_sub(std::time::Duration::from_secs(secs)).unwrap());
            h.app.transfer = Some((p, cut, h.app.base.clone(), h.app.dir.clone()));
            h.frame(Vec::new());
            h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), r)).unwrap();
            h.frame(Vec::new());
            h.frame(Vec::new());
        };
        let cancelled = || Err(("error-cancelled", String::new()));
        for (cut, kept, r) in [(true, 0, Ok(())), (false, 0, Ok(())), (false, 2, Ok(())), (true, 2, cancelled())] {
            end(&mut h, cut, kept, 0, r.clone());
            assert!(h.app.notice.is_none() && h.app.waiting.is_empty(), "cut {cut}, kept {kept}, {r:?}: a window");
        }
        let to = md("move-kept");
        let line = |h: &Harness, id: &str, n: &str| h.app.i18n.t_args(id, &[("n", n), ("dir", &to)]);
        for secs in [0, 11] {
            end(&mut h, true, 2, secs, Ok(()));
            let n = h.app.notice.clone().unwrap_or_else(|| panic!("{secs} s: no message for the originals that stayed"));
            assert_eq!((n.title, n.warning), (h.app.i18n.t("transfer-moved-partly"), true), "{secs} s");
            let kept = format!("\n\n**{}**\n{}", md(&line(&h, "transfer-kept-heading", "2")), line(&h, "transfer-kept-why", "2"));
            assert!(n.text.starts_with(&format!("{}\n\n", line(&h, "transfer-files-moved", "1"))) && n.text.ends_with(&kept), "{secs} s: {}", n.text);
            assert!(h.app.waiting.is_empty() && h.app.jobs_report.is_none(), "{secs} s: said twice");
            h.key(eframe::egui::Key::Enter);
            h.frame(Vec::new());
            assert!(h.app.notice.is_none() && h.app.waiting.is_empty() && h.app.jobs_quiet.is_empty(), "{secs} s: said again after Enter");
        }
        let convert = crate::jobs_report::tests::convert_runs(&mut h);
        end(&mut h, true, 2, 0, Ok(()));
        assert!(h.app.notice.is_some() && h.app.jobs_quiet.is_empty(), "beside a Convert: not said at once, or kept for later too");
        crate::jobs_report::tests::convert_ends(&mut h, &convert);
        let r = h.app.jobs_report.clone().expect("no report of the two jobs");
        assert_eq!(r.parts.iter().filter(|p| p.title == h.app.i18n.t("transfer-moved-partly") && p.warning).count(), 1, "the move not once in the report");
        assert!(h.app.notice.is_none() && h.app.waiting.is_empty(), "a window besides the report");
    }

    /// A true move (`cut`) or copy that ends halfway: two folders merged into those there, `n` files
    /// of the first replaced (to the `.EyeCanSee-trash` beside them, never the system trash), then
    /// `cancel`led, or stopped by an error in the second (a file where a folder goes). Made-up names.
    /// The Cancel comes while a big file of the second waits half way (`source::HALF_WAY`): pressed
    /// from beside the paste with nothing that waits, it came after the end of a paste that went
    /// through the four small files in one go (a computer busy, the folder in memory; 24/12).
    fn halfway(n: usize, cut: bool, cancel: bool) -> (std::sync::Arc<crate::transfer::Progress>, Result<(), Error>) {
        use crate::source::Store;
        let dir = crate::audit_family_1::guard().join("halfway");
        let _ = std::fs::remove_dir_all(&dir);
        let write = |path: String, text: &str| {
            let file = dir.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        for i in 0..n {
            write(format!("a/first/{i}.jpg"), "new");
            write(format!("b/first/{i}.jpg"), "old");
        }
        write("a/first/other.jpg".into(), "new");
        (0..4).for_each(|i| write(format!("a/second/sub/{i}.jpg"), "new"));
        std::fs::create_dir_all(dir.join("b/first")).unwrap();
        std::fs::create_dir_all(dir.join("b/second")).unwrap();
        if cancel {
            // Three chunks of zeros, nothing of it on the disk: its copy waits after the second.
            std::fs::File::create(dir.join("a/second/sub/big.jpg")).unwrap().set_len(3 << 20).unwrap();
        } else {
            write("b/second/sub".into(), "a file");
        }
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let clip = crate::transfer::Clip { op: op.clone(), base: "/".into(), paths: vec!["a/first/".into(), "a/second/".into()], cut, text: String::new() };
        let p = crate::transfer::Progress { replaced: crate::replaced::Replaced::Into(crate::source::Deletion::TrashFolder), ..Default::default() };
        let choices = clip.paths.iter().map(|s| (s.clone(), crate::transfer::Choice::Replace)).collect();
        let go = std::sync::Arc::new(tokio::sync::Semaphore::new(0));
        let r = tokio::runtime::Runtime::new().unwrap().block_on(async {
            // Cancel once the first folder is whole at its place; the paste cannot end before it:
            // the big file of the second waits half way until then.
            let cancelled = async {
                let wait = crate::test_wait::Wait::within(60);
                while cancel && p.files.load(Ordering::Relaxed) <= n {
                    wait.check(|| format!("the first folder whole: {} files of {}", p.files.load(Ordering::Relaxed), n + 1));
                    tokio::task::yield_now().await;
                }
                p.cancel.store(cancel, Ordering::Relaxed);
                go.close();
            };
            let pasting = crate::source::HALF_WAY.scope(go.clone(), crate::transfer::run(&clip, &op, "/", "b/", &choices, &p));
            let ((_, r), ()) = tokio::join!(pasting, cancelled);
            crate::file_undo::seal(&clip, &op, "/", &p).await;
            r
        });
        assert_eq!(r.as_ref().is_err_and(|e| e.0 == "error-cancelled"), cancel, "{r:?}");
        let held = std::fs::read_dir(dir.join("b/first").join(crate::source::TRASH_DIR)).map_or(0, |d| d.count());
        assert!(r.is_err() && held == n, "{r:?}, {held} in the trash");
        (std::sync::Arc::new(p), r)
    }

    /// The window at the end of the paste `p`, `r` (`cut`: a move), closed again.
    fn window(h: &mut crate::audit_family_1::Harness, cut: bool, (p, r): (std::sync::Arc<crate::transfer::Progress>, Result<(), Error>)) -> Option<crate::save_dialogs::Notice> {
        h.app.transfer = Some((p, cut, h.app.base.clone(), h.app.dir.clone()));
        h.frame(Vec::new());
        h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), r)).unwrap();
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(h.app.waiting.is_empty() && h.app.jobs_report.is_none(), "said twice");
        h.app.notice.take()
    }

    /// The files replaced by a move that did not reach its end, as its window says them.
    const IN_TRASH: [(&str, usize, &str); 4] = [
        ("it", 1, "1 file sostituito nel cestino\nL'elemento che l'ha sostituito è rimasto com'è."),
        ("it", 5, "5 file sostituiti nel cestino\nGli elementi che li hanno sostituiti sono rimasti come sono."),
        ("en", 1, "1 replaced file in the trash\nThe item that replaced it was left as it is."),
        ("en", 5, "5 replaced files in the trash\nThe items that replaced them were left as they are."),
    ];

    /// A move stopped by an error, with files already replaced: its window says under the error how
    /// many are in the trash, also over a list; not with none replaced, nor in a copy.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_stopped_move_says_the_files_in_the_trash() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("transfer_end::tests::a_stopped_move_says_the_files_in_the_trash") {
            return;
        }
        let mut h = Harness::new(&folder("move-stopped", &["a.png"]));
        for (lang, n, said) in IN_TRASH {
            h.app.i18n = crate::i18n::I18n::new(lang);
            let (p, r) = halfway(n, true, false);
            let w = window(&mut h, true, (p.clone(), r.clone())).expect("no window for a move stopped");
            assert_eq!((w.title, w.warning), (h.app.i18n.t("transfer-move-stopped"), true));
            // Under it only the files that did not go, with their count (CONTI3).
            let rest = format!("\n\n{said}\n\n4 file");
            assert!(plain(&w.text).contains(&rest) && w.text.contains(&format!("\n\n**{}**\n", said.split_once('\n').unwrap().0)), "{}", w.text);
            assert!(w.copy.unwrap().contains(&rest));
            p.planned.lock().unwrap().clear();
            p.failed.lock().unwrap().push(("a/x.jpg".into(), ("error-detail", "made up".into())));
            let listed = super::transfer_notice(&h.app.i18n, true, ["/b/"; 2], &r, &p).unwrap().text;
            assert!(plain(&listed).contains(&format!("\n\n{said}\n\n1 file ")), "{listed}");
        }
        for (n, cut) in [(0, true), (5, false)] {
            let w = window(&mut h, cut, halfway(n, cut, false)).expect("no window for a paste stopped");
            assert!(!w.text.contains("trash"), "{n} replaced, cut {cut}: {}", w.text);
        }
    }

    /// A move cancelled with files already replaced: a window with its title and how many are in the
    /// trash, no count of the files moved and no triangle; none with no file replaced, nor for a
    /// copy. Beside a Convert the report has the count too, over them, also in Copy.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_cancelled_move_says_the_files_in_the_trash() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("transfer_end::tests::a_cancelled_move_says_the_files_in_the_trash") {
            return;
        }
        let mut h = Harness::new(&folder("move-cancelled", &["a.png"]));
        for (lang, n, said) in IN_TRASH {
            h.app.i18n = crate::i18n::I18n::new(lang);
            let w = window(&mut h, true, halfway(n, true, true)).expect("no window for the files in the trash");
            let (heading, why) = said.split_once('\n').unwrap();
            assert_eq!((w.title, w.text, w.warning, w.copy), (h.app.i18n.t("transfer-move-cancelled"), format!("**{heading}**\n{why}"), false, None));
        }
        for (n, cut) in [(0, true), (5, false)] {
            assert!(window(&mut h, cut, halfway(n, cut, true)).is_none(), "{n} replaced, cut {cut}: a window");
        }
        assert!(h.app.error.is_none(), "{:?}", h.app.error);
        let convert = crate::jobs_report::tests::convert_runs(&mut h);
        let shown = window(&mut h, true, halfway(5, true, true));
        assert!(shown.is_some() && h.app.jobs_quiet.is_empty(), "beside a Convert: not said at once, or kept for later too");
        h.app.notice = shown;
        crate::jobs_report::tests::convert_ends(&mut h, &convert);
        let report = h.app.jobs_report.clone().expect("no report of the two jobs");
        let part = report.parts.iter().find(|p| p.title == "Move cancelled").expect("no move in the report");
        for text in [&plain(&part.text), &part.copy] {
            assert!(text.contains(" files moved to ") && text.ends_with(&format!(" before you cancelled.\n\n{}", IN_TRASH[3].2)), "{text}");
        }
        assert!(!part.warning);
    }

    /// Piero, 28/11: the bold of "To **folder**" is the message's at the end; the box of the copy
    /// under way says the same words plainly, the folder as it is (a `*` and a `_` in its name;
    /// its name only since G3).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn copy_box_says_the_folder_plainly() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("transfer_end::tests::copy_box_says_the_folder_plainly") {
            return;
        }
        let mut h = Harness::new(&folder("cb/al*b_1", &["a.jpg"]));
        h.app.i18n = crate::i18n::I18n::new("en");
        h.keep_painted = true;
        let p = std::sync::Arc::new(crate::transfer::Progress::default());
        h.app.transfer = Some((p, false, h.app.base.clone(), h.app.dir.clone()));
        h.frame(Vec::new());
        h.frame(Vec::new());
        let texts: Vec<&str> = h.painted.iter().map(|(t, _)| t.as_str()).collect();
        assert!(texts.contains(&h.app.i18n.t("transfer-copying").as_str()), "the copy box is not up: {texts:?}");
        let to = texts.iter().find(|t| t.starts_with("To ")).unwrap_or_else(|| panic!("no \"To\" line: {texts:?}"));
        assert!(*to == "To al*b_1", "{to}");
        assert!(!texts.iter().any(|t| t.contains("**")), "stars painted: {texts:?}");
    }

    /// G3 (30/11): the copy box said "To" with the whole path, cut at the box's width, so the
    /// destination folder of a long path was not seen ("In /home/…/tmp-verifica-grasset…"). It
    /// says the name of the folder now, as file managers do, and the whole path in its tip.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn copy_box_names_the_destination_folder() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("transfer_end::tests::copy_box_names_the_destination_folder") {
            return;
        }
        let deep = "cb-long/a_rather_long_folder_name_to_fill_the_box/another_long_folder_on_the_way/Arrivo_it";
        let mut h = Harness::new(&folder(deep, &["a.jpg"]));
        h.keep_painted = true;
        for lang in ["en", "it"] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            let p = std::sync::Arc::new(crate::transfer::Progress::default());
            h.app.transfer = Some((p, false, h.app.base.clone(), h.app.dir.clone()));
            h.frame(Vec::new());
            h.frame(Vec::new());
            let head = h.app.i18n.t_plain("transfer-to", &[("dir", "")]);
            let to = h.painted.iter().map(|(t, _)| t.as_str()).find(|t| t.starts_with(head.as_str())).unwrap_or_else(|| panic!("{lang}: no destination line: {:?}", h.painted));
            assert_eq!(to, format!("{head}Arrivo_it"), "{lang}: the destination folder not seen whole");
        }
    }

    /// #356: a long copy into a folder that is not the one open ends with Open the folder after
    /// Close, and the arrow and Enter open it; into the folder open, no such button (the last item
    /// pasted is selected there already).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn open_the_folder_after_a_long_copy() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("transfer_end::tests::open_the_folder_after_a_long_copy") {
            return;
        }
        let dir = folder("copy-open", &["a.jpg"]);
        folder("copy-open/in", &["b.jpg"]);
        let mut h = Harness::new(&dir);
        let long = |h: &mut Harness, into: String| {
            let p = std::sync::Arc::new(crate::transfer::Progress::default());
            p.files.store(1, Ordering::Relaxed);
            let _ = p.begun.set(std::time::Instant::now().checked_sub(std::time::Duration::from_secs(11)).unwrap());
            h.app.transfer = Some((p, false, h.app.base.clone(), into));
            h.frame(Vec::new());
            h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), Ok(()))).unwrap();
            h.frame(Vec::new());
            h.frame(Vec::new());
            h.app.notice.clone().expect("no message at the end of a long copy")
        };
        let here = h.app.dir.clone();
        assert_eq!(long(&mut h, here.clone()).open, None, "Open the folder for the folder open");
        h.key(eframe::egui::Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.notice.is_none());
        let inside = format!("{here}in/");
        let n = long(&mut h, inside.clone());
        assert_eq!(n.open, Some(crate::navigation::shown(&h.app.base, &inside)));
        h.key(eframe::egui::Key::ArrowRight);
        h.frame(Vec::new());
        h.key(eframe::egui::Key::Enter);
        h.until(|a| a.dir == inside, "Open the folder opened it");
        assert!(h.app.notice.is_none(), "the message stayed");
    }

    /// A message already open (here a stand-in for the end of a batch rotation or an export)
    /// must not vanish when a copy ends with something to say: both are read (Fable, 24/11:
    /// `notice` is one place only, the newer replaced the older).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_copy_ending_keeps_the_message_open() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("transfer_end::tests::a_copy_ending_keeps_the_message_open") {
            return;
        }
        let mut h = Harness::new(&folder("copy-over-message", &["a.jpg"]));
        h.app.notice = Some(crate::save_dialogs::Notice::new("First message".into(), "Read me".into()));
        h.frame(Vec::new());
        let p = std::sync::Arc::new(crate::transfer::Progress::default());
        p.links_skipped.lock().unwrap().push("collegamenti/self".to_string());
        h.app.transfer = Some((p, false, h.app.base.clone(), h.app.dir.clone()));
        h.frame(Vec::new());
        h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), Ok(()))).unwrap();
        h.frame(Vec::new());
        h.frame(Vec::new());
        let shown = h.app.notice.as_ref().map(|n| n.title.clone());
        assert_eq!(shown.as_deref(), Some("First message"), "the end of the copy replaced the message open before it was read");
    }

    /// The names left out of a copy (#203, #205): counted in the heading, singular and plural,
    /// a sentence under it, the names as a list in their order, cut at ten with "and N more" as
    /// its last item; Copy with every name.
    #[test]
    fn refused_names_told() {
        let names = |n: usize| (1..=n).rev().map(|i| format!("album/{i}:a.jpg")).collect::<Vec<_>>();
        let refused = |lang: &str, names: &[String]| end(lang, false, "/arrivo/", Ok(()), [&[], &names.iter().map(String::as_str).collect::<Vec<_>>(), &[]], &[]).unwrap();
        let one = refused("it", &["album/../victim.txt".to_string()]);
        assert_eq!(one.title, "Nessun file copiato");
        assert_eq!(one.text, format!("In **{}**\n\n**1 elemento non copiato per il nome**\n- {}\n\nIl suo nome non si può usare: è rimasto dov'era.", md("/arrivo/"), md("album/../victim.txt")));
        assert!(one.warning && one.save_as.is_none() && one.help.is_none());
        let ten = refused("it", &names(10));
        assert!(plain(&ten.text).starts_with("In /arrivo/\n\n10 elementi non copiati per il nome\n- album/1:a.jpg\n- album/2:a.jpg\n"), "{}", ten.text);
        assert_eq!(ten.text.matches("\n- ").count(), 10);
        assert!(!ten.text.contains("altri") && ten.text.contains(&format!("{}\n\nI loro nomi non si possono usare", md("album/10:a.jpg"))));
        let many = refused("it", &names(15));
        assert!(many.text.contains(&format!("- {}\n- e altri 5\n\n", md("album/10:a.jpg"))) && many.text.matches("\n- ").count() == 11, "{}", many.text);
        // Copy takes all fifteen names, as they are.
        let copy = many.copy.unwrap();
        assert!(copy.starts_with("In /arrivo/\n\n15 elementi non copiati per il nome\n- album/1:a.jpg\n"), "{copy}");
        assert!(copy.ends_with("\n- album/14:a.jpg\n- album/15:a.jpg\n\nI loro nomi non si possono usare: sono rimasti dov'erano.") && copy.matches("\n- ").count() == 15 && !copy.contains("altri"), "{copy}");
        let en = refused("en", &names(12));
        assert_eq!(en.title, "No file copied");
        assert!(plain(&en.text).starts_with("To /arrivo/\n\n12 items not copied because of their names\n- "), "{}", en.text);
        assert!(plain(&en.text).ends_with("\n- and 2 more\n\nTheir names cannot be used: they stayed where they were."));
        assert!(plain(&refused("en", &names(1)).text).ends_with("\n1 item not copied because of its name\n- album/1:a.jpg\n\nIts name cannot be used: it stayed where it was."));
        assert!(refused("it", &names(11)).text.contains("\n- e un altro\n\n"));
        let broken = refused("it", &["a\nb.jpg".to_string()]);
        assert!(broken.text.contains(&format!("- a\u{FFFD}b{}\n\n", md(".jpg"))), "{}", broken.text);
    }

    /// SPONOM: in a move the names left out are not moved, one and many; in a copy, not copied.
    #[test]
    fn refused_names_are_not_moved_in_a_move() {
        for (lang, cut, one, two) in [
            ("en", true, "1 item not moved because of its name", "2 items not moved because of their names"),
            ("en", false, "1 item not copied because of its name", "2 items not copied because of their names"),
            ("it", true, "1 elemento non spostato per il nome", "2 elementi non spostati per il nome"),
            ("it", false, "1 elemento non copiato per il nome", "2 elementi non copiati per il nome"),
        ] {
            for (names, heading) in [(&["a:b.jpg"][..], one), (&["a:b.jpg", "c:d.jpg"], two)] {
                let text = plain(&end(lang, cut, "/in/", Ok(()), [&[], names, &[]], &[]).unwrap().text);
                assert_eq!(text.lines().nth(2), Some(heading), "{text}");
            }
        }
    }

    /// MNT (#424, Piero, 7/12): a move stopped by `error-move-not-told` stops before anything is
    /// moved, deleted or made (`transfer::checked`), so nothing is counted ("N of M"): where it
    /// went, then what stopped it, in two paragraphs; in Italian and English.
    #[test]
    fn a_move_not_told_says_nothing_moved() {
        let p = crate::transfer::Progress::default();
        let not_told = ("error-move-not-told", "a.jpg".to_string());
        let it = super::stopped_lines(&crate::i18n::I18n::new("it"), true, "/arrivo/", &not_told, &p, false);
        assert_eq!(plain(&it), "In /arrivo/\n\nSpostamento fermato prima di copiare a.jpg: è rimasto dov'era.\nEyeCanSee non è riuscito a capire se l'elemento da sostituire e l'originale erano la stessa cosa.");
        let en = super::stopped_lines(&crate::i18n::I18n::new("en"), true, "/in/", &not_told, &p, false);
        assert_eq!(plain(&en), "To /in/\n\nMove stopped before copying a.jpg: it stayed where it was.\nEyeCanSee could not tell whether the item to replace and the original were the same.");
    }

    /// What a move left in its folders (#194): counted and named as the names left out, in one
    /// window with them when both happened.
    #[test]
    fn left_by_a_move_told() {
        let one = end("it", true, "/arrivo/", Ok(()), [&[], &[], &["DCIM/Camera/late.jpg"]], &[]).unwrap();
        assert_eq!(one.title, "Spostato in parte");
        assert_eq!(plain(&one.text), "In /arrivo/\n\n1 elemento non spostato\n- DCIM/Camera/late.jpg\n\nÈ arrivato durante lo spostamento, o qui non si vede: è rimasto dov'era, con la sua cartella.");
        let en = end("en", true, "/in/", Ok(()), [&[], &["album/a:b.jpg"], &["b.jpg", "a.jpg"]], &[]).unwrap();
        assert_eq!(en.title, "Partly moved");
        assert_eq!(plain(&en.text), "To /in/\n\n1 item not moved because of its name\n- album/a:b.jpg\n\nIts name cannot be used: it stayed where it was.\n\n2 items not moved\n- a.jpg\n- b.jpg\n\nThey arrived during the move, or they are not shown here: they stayed where they were, with their folders.");
        assert_eq!(en.copy.as_deref(), Some(plain(&en.text).as_str()));
    }

    /// #356: the lines at the end of a copy that worked, from the numbers: a copy and a move, one
    /// file and many, folders moved whole alone and with files, items skipped, under a second
    /// and with nothing copied; in English and Italian; nothing in bold but the folder.
    #[test]
    fn ended_lines_say_what_was_done() {
        use super::{Done, ended_lines};
        let said = |lang: &str, d: Done| plain(&ended_lines(&crate::i18n::I18n::new(lang), &d, "/to/"));
        let copy = Done { files: 3, bytes: 3 << 20, secs: 30.0, ..Done::default() };
        assert_eq!(said("en", copy), "3 files copied to /to/.\n\n3.0\u{a0}MB in 30 s, 102\u{a0}KB/s on average.");
        assert_eq!(said("it", copy), "3 file copiati in /to/.\n\n3,0\u{a0}MB in 30 s, in media 102\u{a0}KB/s.");
        let one = Done { cut: true, files: 1, bytes: 1 << 30, secs: 75.4, ..Done::default() };
        assert_eq!(said("en", one), "1 file moved to /to/.\n\n1.0\u{a0}GB in 1 min 15 s, 13.6\u{a0}MB/s on average.");
        assert_eq!(said("it", one), "1 file spostato in /to/.\n\n1,0\u{a0}GB in 1 min 15 s, in media 13,6\u{a0}MB/s.");
        let folders = Done { cut: true, folders: 2, ..Done::default() };
        assert_eq!(said("en", folders), "2 folders moved to /to/.");
        assert_eq!(said("it", folders), "2 cartelle spostate in /to/.");
        assert_eq!(said("it", Done { folders: 1, ..folders }), "1 cartella spostata in /to/.");
        let both = Done { cut: true, files: 1, folders: 1, skipped: 1, ..Done::default() };
        assert_eq!(said("en", both), "1 file and 1 folder moved to /to/.\n\n1 item skipped: its name was already there.");
        assert_eq!(said("it", both), "1 file e 1 cartella spostati in /to/.\n\n1 elemento saltato: il nome c'era già.");
        let many = Done { files: 4, folders: 3, skipped: 5, cut: true, ..Done::default() };
        assert_eq!(said("en", many), "4 files and 3 folders moved to /to/.\n\n5 items skipped: their names were already there.");
        assert_eq!(said("it", many), "4 file e 3 cartelle spostati in /to/.\n\n5 elementi saltati: i nomi c'erano già.");
        // Under a second, or nothing copied: no size line; nothing counted: where, as before.
        assert_eq!(said("en", Done { secs: 0.9, ..copy }), "3 files copied to /to/.");
        assert_eq!(said("en", Done { skipped: 2, secs: 40.0, ..Done::default() }), "To /to/\n\n2 items skipped: their names were already there.");
        let bold = ended_lines(&crate::i18n::I18n::new("en"), &both, "/to/");
        assert!(bold.starts_with("1 file and 1 folder moved") && bold.contains("\n\n1 item skipped"), "{bold}");
    }

    /// CTN: the trash folders a copy left out (`Progress::trash_left`) have their line at the
    /// end of the summary, after the items skipped, in the singular and the plural; none without
    /// them. No window of their own: they open none (`transfer_notice`).
    #[test]
    fn trash_folders_left_out_are_counted() {
        use super::{Done, ended_lines};
        let p = crate::transfer::Progress::default();
        p.files.store(2, Ordering::Relaxed);
        p.skipped.store(1, Ordering::Relaxed);
        let said = |lang: &str, p: &crate::transfer::Progress| plain(&ended_lines(&crate::i18n::I18n::new(lang), &Done::of(p, false), "/to/"));
        assert_eq!(said("en", &p), "2 files copied to /to/.\n\n1 item skipped: its name was already there.");
        p.trash_left.lock().unwrap().push("a/.EyeCanSee-trash/".into());
        assert_eq!(said("en", &p), "2 files copied to /to/.\n\n1 item skipped: its name was already there.\n1 .EyeCanSee-trash folder skipped: a copy leaves out EyeCanSee's trash.");
        assert_eq!(said("it", &p), "2 file copiati in /to/.\n\n1 elemento saltato: il nome c'era già.\n1 cartella .EyeCanSee-trash saltata: una copia lascia fuori il cestino di EyeCanSee.");
        p.trash_left.lock().unwrap().push("a/b/.EyeCanSee-trash/".into());
        assert!(said("en", &p).ends_with("\n2 .EyeCanSee-trash folders skipped: a copy leaves out EyeCanSee's trash."));
        assert!(said("it", &p).ends_with("\n2 cartelle .EyeCanSee-trash saltate: una copia lascia fuori il cestino di EyeCanSee."));
        assert!(super::transfer_notice(&crate::i18n::I18n::new("en"), false, ["/to/"; 2], &Ok(()), &p).is_none(), "no window of their own");
    }

    /// A copy that worked, with 2 of its 3 files copied (one could not be read), 2 MB, 12 s
    /// from the start of the paste.
    fn two_of_three() -> crate::transfer::Progress {
        let p = crate::transfer::Progress::default();
        p.files.store(2, Ordering::Relaxed);
        p.files_total.store(3, Ordering::Relaxed);
        p.done.store(2 << 20, Ordering::Relaxed);
        let _ = p.begun.set(std::time::Instant::now().checked_sub(std::time::Duration::from_secs(12)).unwrap());
        p
    }

    /// F2: the end of a copy counts the files copied, not those it was to copy: with a file not
    /// read it said one more.
    #[test]
    fn the_files_copied_are_counted() {
        let p = two_of_three();
        for (lang, copied, moved) in [("en", "2 files copied to /to/.", "2 files moved to /to/."), ("it", "2 file copiati in /to/.", "2 file spostati in /to/.")] {
            let i18n = crate::i18n::I18n::new(lang);
            assert!(super::quiet_copy(&i18n, false, ["/to/"; 2], &Ok(()), &p).copy.starts_with(&format!("{copied}\n\n")), "{lang}");
            assert!(super::quiet_copy(&i18n, true, ["/to/"; 2], &Ok(()), &p).copy.starts_with(&format!("{moved}\n\n")), "{lang}");
        }
    }

    /// F2: the message that lists what a copy left out says on top what the others say: how many
    /// files went where, how much in how long; it said only "To" and the folder.
    #[test]
    fn the_list_has_the_count_on_top() {
        let p = two_of_three();
        *p.failed.lock().unwrap() = vec![("a/c.jpg".to_string(), ("error-detail", "timeout".to_string()))];
        let n = super::transfer_notice(&crate::i18n::I18n::new("en"), false, ["/in/"; 2], &Ok(()), &p).unwrap();
        assert!(plain(&n.text).starts_with("2 files copied to /in/.\n\n2.0\u{a0}MB in "), "{}", n.text);
        assert!(plain(&n.text).contains("/s on average.\n\n1 item not copied\n"), "{}", n.text);
        assert!(n.text.starts_with(&format!("2 files copied to **{}**", md("/in/"))), "{}", n.text);
        // Stopped at an error: the files done before it, and why (audit F.6 (b) of 27/11).
        let stopped = super::transfer_notice(&crate::i18n::I18n::new("en"), false, ["/in/"; 2], &Err(("error-detail", "x".into())), &p).unwrap();
        assert!(plain(&stopped.text).starts_with("2 of 3 files copied to /in/ before it stopped.\n\n"), "{}", stopped.text);
        assert!(plain(&stopped.text).contains("\n\n1 item not copied\n"), "{}", stopped.text);
    }

    /// Audit F.6 (b) of 27/11: a copy stopped by an error that also left something out (here a file
    /// not read) said where it went and the list, but not why it stopped: the reason was only in
    /// the error bar, which a change of place clears (P7 of 26/11, put right then only for the copy
    /// with no list, `quiet_copy`). On top it says what that one says: the files done, and why.
    #[test]
    fn a_copy_stopped_with_a_list_says_why() {
        let p = two_of_three();
        *p.failed.lock().unwrap() = vec![("a/c.jpg".to_string(), ("error-detail", "timeout".to_string()))];
        let gone: Result<(), Error> = Err(("error-phone-disconnected", "device disconnected".into()));
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            for cut in [false, true] {
                let n = super::transfer_notice(&i18n, cut, ["/in/"; 2], &gone, &p).unwrap();
                let alone = super::quiet_copy(&i18n, cut, ["/in/"; 2], &gone, &p);
                // Its last line, how many did not arrive, is the heading of the list (D441).
                let (top, count) = alone.text.rsplit_once("\n\n").unwrap();
                assert!(n.text.starts_with(&format!("{top}\n\n**{}**\n- ", md(count))), "{lang}: why it stopped is not said: {}", n.text);
                assert!(n.copy.as_deref().is_some_and(|c| c.starts_with(&format!("{}\n- ", alone.copy))), "{lang}: {:?}", n.copy);
            }
        }
    }

    /// Audit F.8 of 27/11: a folder moved from a server with a name below it left out (`\` in it):
    /// the folder stays whole by choice, so its files were copied, not moved; the message said
    /// "2 files moved". And "not valid on this computer" also for a phone or a server as the
    /// destination: the name cannot be used where it goes.
    #[test]
    fn a_folder_kept_by_a_name_left_out_is_copied_not_moved() {
        use std::collections::HashMap;
        use crate::audit_family_1::fake_ftp;
        use crate::source::Store;
        let dir = std::env::temp_dir().join(format!("eyecansee-kept-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pc")).unwrap();
        let mut tree = fake_ftp::Tree::default();
        tree.folder("/album", &[("a.jpg", b"a"), ("b.jpg", b"b"), ("x\\y.jpg", b"x")]);
        let (target, tree) = fake_ftp::start(tree);
        let from = Store::Ftp(crate::ftp::Server::shared(target));
        let to = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let clip = crate::transfer::Clip { op: from, base: "ftp://tester@127.0.0.1/".into(), paths: vec!["album/".into()], cut: true, text: String::new() };
        let mut p = crate::transfer::Progress::default();
        let (gone, r) = tokio::runtime::Runtime::new().unwrap().block_on(crate::transfer::run(&clip, &to, "/", "pc/", &HashMap::new(), &p));
        // How long the copy took is not what this test checks: from a second on (a slow runner)
        // the message gets the line "… in 2 s, … on average." under the first.
        p.begun = std::sync::OnceLock::new();
        let copied = dir.join("pc/album/a.jpg").exists() && dir.join("pc/album/b.jpg").exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(r.is_ok() && gone.is_empty() && copied, "{r:?} {gone:?} copied: {copied}");
        assert!(tree.lock().unwrap().files.contains_key("/album/a.jpg"), "the original went");
        let en = plain(&super::transfer_notice(&crate::i18n::I18n::new("en"), true, ["/pc/"; 2], &r, &p).unwrap().text);
        assert!(!en.contains("moved to"), "said moved, its folder stayed whole: {en}");
        assert!(en.starts_with("2 files copied to /pc/.\n\n2 files not moved\nThey were copied, but the originals stayed where they were.\n\n1 item not moved because of its name\n"), "{en}");
        assert!(!en.contains("this computer"), "{en}");
        let it = plain(&super::transfer_notice(&crate::i18n::I18n::new("it"), true, ["/pc/"; 2], &r, &p).unwrap().text);
        assert!(it.starts_with("2 file copiati in /pc/.\n\n2 file non spostati\nSono stati copiati, ma gli originali sono rimasti dov'erano.\n\n1 elemento non spostato per il nome\n- album/x\\y.jpg\n\nIl suo nome non si può usare: è rimasto dov'era."), "{it}");
    }

    /// The part of a quiet copy, in English and Italian: finished, moved, cancelled, stopped.
    #[test]
    fn quiet_copy_says_what_happened() {
        use super::quiet_copy;
        let p = crate::transfer::Progress::default();
        p.files.store(1, Ordering::Relaxed);
        p.files_total.store(3, Ordering::Relaxed);
        for (lang, done, moved, cancelled) in [
            // The files copied, not those to copy (#356).
            ("en", "Copy finished|1 file copied to /to/.", "Move finished|1 file moved to /to/.", "Copy cancelled|1 of 3 files copied to /to/ before you cancelled."),
            ("it", "Copia finita|1 file copiato in /to/.", "Spostamento finito|1 file spostato in /to/.", "Copia annullata|1 file su 3 copiati in /to/ prima dell'annullamento."),
        ] {
            let i18n = crate::i18n::I18n::new(lang);
            let said = |cut, r: Result<(), crate::source::Error>| {
                let part = quiet_copy(&i18n, cut, ["/to/"; 2], &r, &p);
                format!("{}|{}", part.title, part.copy)
            };
            assert_eq!(said(false, Ok(())), done);
            assert_eq!(said(true, Ok(())), moved);
            assert_eq!(said(false, Err(("error-cancelled", String::new()))), cancelled);
            assert!(said(false, Err(("error-no-host", "nas".into()))).starts_with(&i18n.t("transfer-copy-stopped")));
        }
    }

    /// Piero, 28/11: the window of a move stopped because what it would replace is the item itself
    /// ("Spostamento interrotto") said the folder and the name in plain text: both in bold, kept
    /// as they are inside (a `*` and a `_` in the name); Copy without the stars.
    #[test]
    fn a_stopped_move_says_the_folder_and_the_name_in_bold() {
        let p = crate::transfer::Progress::default();
        let same: Result<(), Error> = Err(("error-move-same-item", "al*bum_1".into()));
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let part = super::quiet_copy(&i18n, true, ["/home/p/Scrivania/"; 2], &same, &p);
            assert!(part.text.contains(&format!("**{}**", md("/home/p/Scrivania/"))), "{lang}: the folder not in bold: {}", part.text);
            // The line of what went wrong is all in bold, the name with it (Piero, 23/12).
            assert!(part.text.lines().any(|l| l.starts_with("**") && l.ends_with("**") && l.contains(&md("al*bum_1"))), "{lang}: the name not in bold: {}", part.text);
            assert!(!part.copy.contains("**") && part.copy.contains("/home/p/Scrivania/") && part.copy.contains("al*bum_1"), "{lang}: {}", part.copy);
        }
    }

    /// The bold of 28/11 changes the look only: the words of a copy stopped by an error, as Copy
    /// gives them, are what they were for a name, an error the system gave, a library's text
    /// (apart, in brackets) and an unplugged phone; the error in its own paragraph (FINOP).
    #[test]
    fn a_stopped_copy_reads_as_before() {
        let p = crate::transfer::Progress::default();
        let said = |lang: &str, cut: bool, e: Error| plain(&super::quiet_copy(&crate::i18n::I18n::new(lang), cut, ["/in/"; 2], &Err(e), &p).text);
        assert_eq!(said("en", true, ("error-move-same-item", "al*bum_1".into())), "To /in/\n\nMove stopped: the destination already has al*bum_1, and it is the same item, reached through another address or a link.\nIt stayed as it was.");
        assert_eq!(said("it", false, ("error-source", "PermissionDenied (permanent) at write, context: { service: fs, path: a/b_c.jpg } => permission denied, source: Permission denied (os error 13)".into())), "In /in/\n\nImpossibile aprire la cartella: Accesso negato a \"b_c.jpg\": il file o la cartella sono protetti e non hai il permesso di leggerli o cambiarli.");
        assert_eq!(said("en", false, ("error-source", "connection reset by peer".into())), "To /in/\n\nCannot open the folder\n(connection reset by peer)");
        // The phone's own text in English goes to the log only (Fable, 7/12); it comes first (P267).
        assert_eq!(said("it", true, ("error-phone-disconnected", "device disconnected".into())), "Il telefono è stato scollegato.");
        // Not a server: where the files were going is still said.
        assert!(said("it", true, (crate::source::SILENT, "nas.example".into())).starts_with("In /in/\n\n"));
    }

    /// P7 of 26/11: a copy stopped by an unplugged phone says so, with the files done before; the
    /// error bar that said it was cleared when the window went to the home folder.
    #[test]
    fn a_copy_stopped_by_an_error_says_it_alone() {
        use super::{quiet_copy, said_alone};
        let gone: Result<(), crate::source::Error> = Err(("error-phone-disconnected", "device disconnected".into()));
        assert!(said_alone(&gone, false), "stopped: a message even when short");
        assert!(!said_alone(&Err(("error-cancelled", String::new())), true), "cancelled: none");
        assert!(said_alone(&Ok(()), true) && !said_alone(&Ok(()), false));
        let p = crate::transfer::Progress::default();
        p.files.store(2, Ordering::Relaxed);
        p.files_total.store(5, Ordering::Relaxed);
        let i18n = crate::i18n::I18n::new("it");
        let part = quiet_copy(&i18n, false, ["/to/"; 2], &gone, &p);
        assert_eq!(part.title, "Copia interrotta");
        assert_eq!(part.copy, "Il telefono è stato scollegato.\n\n2 file su 5 copiati in /to/ prima dell'interruzione.\n\n3 file non copiati: gli originali sono rimasti dov'erano.");
        // One left out before, for a reason of its own: named under the one count of all (D441).
        p.left_files.store(1, Ordering::Relaxed);
        p.failed.lock().unwrap().push(("a.jpg".into(), ("error-detail", "made up".into())));
        let listed = super::transfer_notice(&i18n, false, ["/to/"; 2], &gone, &p).unwrap().copy.unwrap();
        assert!(listed.ends_with("\n\n3 file non copiati: gli originali sono rimasti dov'erano.\n- a.jpg: made up\n- e altri 2"), "{listed}");
    }

    /// FINOP (Piero's P188, 23/12): the window of a move of which one file moved and one was only
    /// copied, on a server where a name could be mistaken for another: the title and the triangle
    /// say it is not all done, then a paragraph for each thing: what was done, how much in how
    /// long, and the file not moved, under its heading, with why. Made-up folder and name.
    #[test]
    fn a_move_not_all_done_reads_in_blocks() {
        let p = crate::transfer::Progress::default();
        p.files.store(2, Ordering::Relaxed);
        p.kept.store(1, Ordering::Relaxed);
        p.done.store(2 << 20, Ordering::Relaxed);
        let _ = p.kept_why.set((crate::ftp::stopped::NAME, "sposta\u{1} prova".into()));
        let _ = p.begun.set(std::time::Instant::now().checked_sub(std::time::Duration::from_secs(2)).unwrap());
        for (lang, title, first, kept) in [
            ("it", "Spostato in parte", "1 file spostato in /to/.\n\n2,0 MB in ", ".\n\n1 file non spostato\nÈ stato copiato, ma l'originale è rimasto dov'era.\nMotivo: in sposta c'è « prova», un nome che comincia con uno spazio.\nSu questo server si può confondere con un altro nome, quindi lì EyeCanSee non elimina niente."),
            ("en", "Partly moved", "1 file moved to /to/.\n\n2.0 MB in ", ".\n\n1 file not moved\nIt was copied, but the original stayed where it was.\nReason: sposta contains “ prova”, a name that begins with a space.\nOn this server it could be mistaken for another name, so EyeCanSee deletes nothing there."),
        ] {
            let part = super::quiet_copy(&crate::i18n::I18n::new(lang), true, ["/to/"; 2], &Ok(()), &p);
            assert_eq!((part.title.as_str(), part.warning), (title, true));
            let copy = part.copy.replace(crate::human::NBSP, " ");
            assert!(copy.ends_with(kept), "{copy}");
            // "2 s, …", or some more on a slow computer: the clock goes on while the test does.
            let secs = copy.strip_prefix(first).and_then(|c| c.split_once(" s, ")).and_then(|(secs, _)| secs.parse::<u64>().ok());
            assert!(secs.is_some_and(|s| s >= 2), "{copy}");
            assert_eq!(part.text.split("\n\n").count(), 3, "{}", part.text);
        }
        // No file moved at all: the first sentence says they were copied, the title is the same.
        p.kept.store(2, Ordering::Relaxed);
        let part = super::quiet_copy(&crate::i18n::I18n::new("it"), true, ["/to/"; 2], &Ok(()), &p);
        assert_eq!(part.title, "Spostato in parte");
        assert!(part.copy.starts_with("2 file copiati in /to/.\n\n") && part.copy.contains("\n\n2 file non spostati\nSono stati copiati, ma gli originali sono rimasti dov'erano."), "{}", part.copy);
    }

    /// D350: a move on an FTP server stopped by an error, some files only copied: why their originals
    /// stayed is said right under them, before the error, and once; also with a list of files not
    /// copied below. A phone gone is said first, and last how many did not arrive (P267), over that list
    /// (D441). Made-up folder and names.
    #[test]
    fn a_stopped_move_says_why_its_originals_stayed() {
        for (lang, top, kept, why, left) in [
            ("en", "1 of 5 files moved to /to/ before it stopped.", "2 files not moved\nThey were copied, but the originals stayed where they were.", "Reason: sposta contains “ prova”, a name that begins with a space.\nOn this server it could be mistaken for another name, so EyeCanSee deletes nothing there.", "2 more files were not moved: they stayed where they were."),
            ("it", "1 file su 5 spostati in /to/ prima dell'interruzione.", "2 file non spostati\nSono stati copiati, ma gli originali sono rimasti dov'erano.", "Motivo: in sposta c'è « prova», un nome che comincia con uno spazio.\nSu questo server si può confondere con un altro nome, quindi lì EyeCanSee non elimina niente.", "Altri 2 file non spostati: sono rimasti dov'erano."),
        ] {
            let i18n = crate::i18n::I18n::new(lang);
            let p = crate::transfer::Progress::default();
            p.files.store(3, Ordering::Relaxed);
            p.files_total.store(5, Ordering::Relaxed);
            p.kept.store(2, Ordering::Relaxed);
            let _ = p.kept_why.set((crate::ftp::stopped::NAME, "sposta\u{1} prova".into()));
            for id in [crate::source::SILENT, crate::mtp::DISCONNECTED] {
                p.failed.lock().unwrap().clear();
                let stopped: Result<(), Error> = Err((id, "nas.example".into()));
                let error = plain(&crate::save_dialogs::headed(&i18n.error_md(id, "nas.example"))).replace(crate::human::NBSP, " ");
                let wanted = match id {
                    crate::mtp::DISCONNECTED => format!("{error}\n\n{top}\n\n{kept}\n{why}\n\n{left}"),
                    _ => format!("{top}\n\n{kept}\n{why}\n\n{error}"),
                };
                let alone = super::quiet_copy(&i18n, true, ["/to/"; 2], &stopped, &p).copy.replace(crate::human::NBSP, " ");
                assert_eq!(alone, wanted, "{lang}: alone");
                p.failed.lock().unwrap().push(("sposta/a.jpg".into(), ("error-source", "made up".into())));
                let listed = super::transfer_notice(&i18n, true, ["Made-up", "/to/"], &stopped, &p).unwrap().copy.unwrap().replace(crate::human::NBSP, " ");
                let list = if id == crate::mtp::DISCONNECTED { "\n- " } else { "\n\n" };
                assert!(listed.starts_with(&format!("{wanted}{list}")) && listed.contains("a.jpg"), "{lang}: {listed}");
                assert_eq!(listed.matches(why).count(), 1, "{lang}: said again: {listed}");
            }
        }
    }

    /// A stick pulled out while a move wrote on it, said by Windows with 55 (Windows 11, 27/12: 12 files,
    /// 5 moved, 1 only copied, 6 not reached): once told of its disk (`stick::told`), the work stops as
    /// with 433, and the window has every line, the files not moved too. Made-up name.
    #[test]
    fn a_move_stopped_by_a_disk_gone_has_every_line() {
        let raw = "Unexpected (temporary) at write, context: { service: fs, path: to/a.jpg, size: 1048576, written: 6291456 } => uncategorized error, source: made up (os error 55)";
        let told = ("error-detail", format!("{raw}{}", crate::stick::GONE));
        let stopped: Result<(), Error> = Err(crate::stick::stops(&[], &told, None).unwrap());
        let p = crate::transfer::Progress::default();
        p.files.store(6, Ordering::Relaxed);
        p.files_total.store(12, Ordering::Relaxed);
        p.kept.store(1, Ordering::Relaxed);
        for (lang, title, lines) in [
            ("en", "Move stopped", ["The disk was disconnected.", "5 of 12 files moved to /to/ before it stopped.", "1 file not moved\nIt was copied, but the original stayed where it was.", "6 more files were not moved: they stayed where they were."]),
            ("it", "Spostamento interrotto", ["Il disco è stato scollegato.", "5 file su 12 spostati in /to/ prima dell'interruzione.", "1 file non spostato\nÈ stato copiato, ma l'originale è rimasto dov'era.", "Altri 6 file non spostati: sono rimasti dov'erano."]),
        ] {
            let part = super::quiet_copy(&crate::i18n::I18n::new(lang), true, ["/to/"; 2], &stopped, &p);
            assert_eq!((part.title.as_str(), part.copy.replace(crate::human::NBSP, " ")), (title, lines.join("\n\n")), "{lang}");
        }
    }

    /// P267: one file alone not moved, under one only copied, and with none copied.
    #[test]
    fn one_file_not_moved_by_a_phone_gone() {
        let gone: Result<(), Error> = Err((crate::mtp::DISCONNECTED, "made up".into()));
        for (lang, more, alone) in [
            ("en", "1 more file was not moved: it stayed where it was.", "1 file was not moved: it stayed where it was."),
            ("it", "Un altro file non spostato: è rimasto dov'era.", "1 file non spostato: è rimasto dov'era."),
        ] {
            let p = crate::transfer::Progress::default();
            p.files.store(2, Ordering::Relaxed);
            p.files_total.store(3, Ordering::Relaxed);
            for (kept, wanted) in [(1, more), (0, alone)] {
                p.kept.store(kept, Ordering::Relaxed);
                let copy = super::quiet_copy(&crate::i18n::I18n::new(lang), true, ["/to/"; 2], &gone, &p).copy;
                assert_eq!(copy.rsplit("\n\n").next(), Some(wanted), "{lang}, {kept} only copied: {copy}");
            }
        }
    }

    /// A paste that brought `files` of its `total` files and left out `failed`, as it writes them down.
    fn left_out_of(files: usize, total: usize, failed: &[(&str, Error)]) -> crate::transfer::Progress {
        let p = crate::transfer::Progress::default();
        p.files.store(files, Ordering::Relaxed);
        p.files_total.store(total, Ordering::Relaxed);
        p.left_files.store(failed.len(), Ordering::Relaxed);
        *p.failed.lock().unwrap() = failed.iter().map(|(path, e)| (path.to_string(), e.clone())).collect();
        p
    }

    /// The error of a paste stopped by a disk unplugged (`stick::stops`).
    fn disk_gone() -> Error {
        ("error-detail", crate::stick::GONE.to_string())
    }

    fn unread() -> Error {
        ("error-detail", "made up".to_string())
    }

    /// D441 (27/12, a stick unplugged halfway): the window said "46 files not copied" over "13 items not
    /// copied", with the originals said twice. The files not copied are counted once: with those copied
    /// they make the total, and the names shown with "and N more" make that count, in Copy too. Copies
    /// and moves, a disk and a phone. Made-up names.
    #[test]
    fn d441_the_files_not_copied_are_counted_once() {
        let names: Vec<String> = (1..=13).map(|i| format!("made-up-{i:02}.jpg")).collect();
        let failed: Vec<(&str, Error)> = names.iter().map(|n| (n.as_str(), unread())).collect();
        let p = left_out_of(21, 80, &failed);
        for (lang, cut, not, items, stayed, title) in [
            ("en", false, "not copied", "items not", "stayed where they were", "59 files were not copied: the originals stayed where they were."),
            ("en", true, "not moved", "13 files not", "stayed where they were", "59 files were not moved: they stayed where they were."),
            ("it", false, "non copiat", "elementi non", "rimasti dov'erano", "59 file non copiati: gli originali sono rimasti dov'erano."),
            ("it", true, "non spostat", "13 file non", "rimasti dov'erano", "59 file non spostati: sono rimasti dov'erano."),
        ] {
            for error in [disk_gone(), (crate::mtp::DISCONNECTED, "made up".to_string())] {
                let n = super::transfer_notice(&crate::i18n::I18n::new(lang), cut, ["/to/"; 2], &Err(error), &p).unwrap();
                assert!(n.text.contains(&format!("\n\n**{}**\n- ", md(title))), "{}", n.text);
                for (said, shown, why) in [(plain(&n.text), 10, ""), (n.copy.unwrap(), 13, ": made up")] {
                    let told: Vec<&str> = said.lines().filter(|l| l.contains(not)).collect();
                    assert_eq!(told, [title], "{said}");
                    let first = |line: &str| line.split(' ').find_map(|w| w.parse::<usize>().ok()).unwrap();
                    assert!(said.lines().any(|l| l.contains("80") && first(l) == 21) && 21 + first(told[0]) == 80, "{said}");
                    assert!(!said.contains(items) && said.matches(stayed).count() == 1, "{said}");
                    let list: Vec<&str> = said.lines().filter_map(|l| l.strip_prefix("- ")).collect();
                    let (more, listed) = list.split_last().unwrap();
                    let wanted: Vec<String> = names[..shown].iter().map(|name| format!("{name}{why}")).collect();
                    assert_eq!(listed, wanted, "{said}");
                    assert_eq!(listed.len() + first(more), 59, "{said}");
                    assert!(said.ends_with(more), "{said}");
                }
            }
        }
    }

    /// D441: with no file left but those listed the count is said once, with no "and N more"; one file
    /// alone in the singular. Under the files a move only copied, "more" files. Made-up names.
    #[test]
    fn d441_only_the_files_listed() {
        let it = crate::i18n::I18n::new("it");
        let said = |cut, p: &crate::transfer::Progress| super::transfer_notice(&it, cut, ["/to/"; 2], &Err(disk_gone()), p).unwrap().copy.unwrap().replace(crate::human::NBSP, " ");
        let three = left_out_of(2, 5, &[("c.jpg", unread()), ("a.jpg", unread()), ("b.jpg", unread())]);
        assert_eq!(said(false, &three), "Il disco è stato scollegato.\n\n2 file su 5 copiati in /to/ prima dell'interruzione.\n\n3 file non copiati: gli originali sono rimasti dov'erano.\n- a.jpg: made up\n- b.jpg: made up\n- c.jpg: made up");
        let one = left_out_of(2, 3, &[("a.jpg", unread())]);
        assert!(said(false, &one).ends_with("\n\n1 file non copiato: l'originale è rimasto dov'era.\n- a.jpg: made up"), "{}", said(false, &one));
        // The photo without its .xmp is told before the count, which has the list under it.
        three.kept.store(1, Ordering::Relaxed);
        three.without_xmp.store(1, Ordering::Relaxed);
        assert_eq!(said(true, &three), "Il disco è stato scollegato.\n\n1 file su 5 spostati in /to/ prima dell'interruzione.\n\n1 file non spostato\nÈ stato copiato, ma l'originale è rimasto dov'era.\n\nDi 1 foto manca il file .xmp: è rimasto dov'era.\n\nAltri 3 file non spostati: sono rimasti dov'erano.\n- a.jpg: made up\n- b.jpg: made up\n- c.jpg: made up");
    }

    /// D441: under the one count each file keeps its reason, in a few words in the window and whole in Copy.
    #[test]
    fn d441_the_reasons_stay() {
        let p = left_out_of(1, 6, &[("a/c.jpg", unread()), ("a/b.jpg", (crate::fault::SERVER_CUT, "b.jpg\u{1}made up".into()))]);
        let n = super::transfer_notice(&crate::i18n::I18n::new("en"), false, ["/to/"; 2], &Err(disk_gone()), &p).unwrap();
        let title = "\n\n5 files were not copied: the originals stayed where they were.\n";
        assert!(plain(&n.text).ends_with(&format!("{title}- a/b.jpg: the server stopped sending it before the end\n- a/c.jpg\n- and 3 more")), "{}", n.text);
        let copy = n.copy.unwrap();
        assert!(copy.contains(&format!("{title}- a/b.jpg: The server stopped sending ")) && copy.ends_with("(made up)\n- a/c.jpg: made up\n- and 3 more"), "{copy}");
    }

    /// CONTI3: with the files to copy known by name, a server that answers no more has the one count too;
    /// "and N more" counts neither a folder named with its files nor a `.xmp` twice, and a folder gone
    /// from under the copy says nothing of where its files are. Made-up names.
    #[test]
    fn conti3_the_names_make_the_count() {
        let it = crate::i18n::I18n::new("it");
        let silent = (crate::source::SILENT, "nas.example".to_string());
        let of = |left: usize, failed: &[(&str, Error)], planned: &[&str]| {
            let p = left_out_of(1, planned.len(), failed);
            p.left_files.store(left, Ordering::Relaxed);
            *p.planned.lock().unwrap() = planned.iter().map(|f| f.to_string()).collect();
            p
        };
        let list = |e: &Error, p: &crate::transfer::Progress| super::transfer_notice(&it, false, ["/to/"; 2], &Err(e.clone()), p).map(|n| n.copy.unwrap().rsplit("\n\n").next().unwrap().to_string());
        let stayed = |n: usize| format!("{n} file non copiati: gli originali sono rimasti dov'erano.");
        let four = ["a.jpg", "b.jpg", "c.jpg", "d.jpg"];
        assert_eq!(list(&silent, &of(1, &[("b.jpg", unread())], &four)), Some(format!("{}\n- b.jpg: made up\n- c.jpg\n- d.jpg", stayed(3))));
        // The `.xmp` of a photo that arrived: one more that was not copied.
        assert_eq!(list(&silent, &of(0, &[("a.jpg.xmp", unread())], &four[..3])), Some(format!("{}\n- a.jpg.xmp: made up\n- b.jpg\n- c.jpg", stayed(3))));
        // A folder that was not made, with the two files below it.
        let below = ["a.jpg", "f/b.jpg", "f/c.jpg", "d.jpg"];
        assert_eq!(list(&silent, &of(2, &[("f/", unread())], &below)), Some(format!("{}\n- f/: made up\n- d.jpg\n- e altri 2", stayed(3))));
        assert_eq!(list(&(crate::source::NOT_FOUND, "from/".into()), &of(0, &[], &four)), None);
    }

    /// CONTI3: with a file gone among those not copied there is one count too, which does not say that it
    /// stayed where it was; the others did. Made-up names.
    #[test]
    fn conti3_one_count_with_a_file_gone() {
        for (lang, cut, heading, stayed) in [
            ("en", false, "4 items not copied", "The other originals stayed where they were."),
            ("en", true, "4 files not moved", "The other originals stayed where they were."),
            ("it", false, "4 elementi non copiati", "Gli altri originali sono rimasti dov'erano."),
            ("it", true, "4 file non spostati", "Gli altri originali sono rimasti dov'erano."),
        ] {
            let i18n = crate::i18n::I18n::new(lang);
            let p = left_out_of(1, 5, &[("a.jpg", (crate::source::NOT_FOUND, "a.jpg".into()))]);
            *p.planned.lock().unwrap() = ["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg"].map(String::from).to_vec();
            let text = plain(&super::transfer_notice(&i18n, cut, ["/to/"; 2], &Err(disk_gone()), &p).unwrap().text);
            let gone = i18n.t("fault-not-found-brief");
            assert!(text.ends_with(&format!("\n\n{heading}\n- a.jpg: {gone}\n- c.jpg\n- d.jpg\n- e.jpg\n\n{stayed}")), "{text}");
        }
    }

    /// D441, a guard: where the files not copied are not all of one kind, or are not all counted, the
    /// window is the one of before: inside one phone, stopped by a server, at the end of the
    /// copy, with names refused, files not replaced, files never tried, or more names than files counted (a
    /// photo with its `.xmp`). A file gone is in the one count (CONTI3). Made-up names.
    #[test]
    fn d441_the_other_windows_as_before() {
        type Set<'a> = &'a dyn Fn(&crate::transfer::Progress);
        let it = crate::i18n::I18n::new("it");
        let (done, disk) = ("2 file su 5 copiati in /to/ prima dell'interruzione.", "Il disco è stato scollegato.");
        let (rest, one) = ("2 file non copiati: gli originali sono rimasti dov'erano.", "1 elemento non copiato\n- a.jpg\n\nL'originale è rimasto dov'era.");
        let gone = || Err(disk_gone());
        let cases: [(Result<(), Error>, Set, Vec<&str>); 8] = [
            (gone(), &|p| p.inside_phone.store(true, Ordering::Relaxed), vec![disk, done, one]),
            (gone(), &|p| p.failed.lock().unwrap()[0].1 = (crate::source::NOT_FOUND, "a.jpg".into()), vec![disk, done, "3 elementi non copiati\n- a.jpg: non c'è più\n- e altri 2\n\nGli altri originali sono rimasti dov'erano."]),
            (Err((crate::source::SILENT, "nas.example".into())), &|_| {}, vec![done, "Il server nas.example non risponde: controlla che sia acceso e raggiungibile, poi riprova.", one]),
            (Ok(()), &|_| {}, vec!["2 file copiati in /to/.", one]),
            (gone(), &|p| p.refused.lock().unwrap().push("x:y.jpg".into()), vec![disk, done, rest, "1 elemento non copiato per il nome\n- x:y.jpg\n\nIl suo nome non si può usare: è rimasto dov'era.", one]),
            (gone(), &|p| p.not_replaced.lock().unwrap().push(("z.jpg".into(), "to/z.jpg".into(), unread())), vec![disk, done, rest, one]),
            (gone(), &|p| p.never_tried.store(2, Ordering::Relaxed), vec![disk, done, rest, one, "La copia si è fermata dopo tre file di fila non arrivati interi: altri 2 file non sono stati copiati."]),
            (gone(), &|p| { p.files.store(4, Ordering::Relaxed); p.failed.lock().unwrap().push(("a.jpg.xmp".into(), unread())) }, vec![disk, "4 file su 5 copiati in /to/ prima dell'interruzione.", "2 elementi non copiati\n- a.jpg\n- a.jpg.xmp\n\nGli originali sono rimasti dov'erano."]),
        ];
        for (i, (r, set, blocks)) in cases.into_iter().enumerate() {
            let p = left_out_of(2, 5, &[("a.jpg", unread())]);
            set(&p);
            let text = plain(&super::transfer_notice(&it, false, ["/to/"; 2], &r, &p).unwrap().text).replace(crate::human::NBSP, " ");
            let wanted = blocks.join("\n\n").replace("dov'era.\n\nLa copia", "dov'era.\nLa copia");
            // The files not replaced have their own part after this one.
            if i == 5 { assert!(text.starts_with(&format!("{wanted}\n\n")), "{text}") } else { assert_eq!(text, wanted, "case {i}") }
        }
    }

    /// XMPDET: the photos without their `.xmp`, or with the old one, come last, one and many, with the
    /// phone unplugged or silent. Not inside one phone, which may still end the file.
    #[test]
    fn photos_without_their_xmp_told() {
        for (lang, old, one, two) in [
            ("en", false, "The .xmp file of 1 photo is missing: it stayed where it was.", "The .xmp file of 2 photos is missing: it stayed where it was."),
            ("en", true, "Next to 1 photo there is still the old .xmp file: the new one did not arrive.", "Next to 2 photos there is still the old .xmp file: the new one did not arrive."),
            ("it", false, "Di 1 foto manca il file .xmp: è rimasto dov'era.", "Di 2 foto manca il file .xmp: è rimasto dov'era."),
            ("it", true, "Accanto a 1 foto c'è ancora il file .xmp di prima: quello nuovo non è arrivato.", "Accanto a 2 foto c'è ancora il file .xmp di prima: quello nuovo non è arrivato."),
        ] {
            let p = crate::transfer::Progress::default();
            p.files.store(2, Ordering::Relaxed);
            p.files_total.store(3, Ordering::Relaxed);
            let gone = |id| super::quiet_copy(&crate::i18n::I18n::new(lang), false, ["/to/"; 2], &Err((id, "made up".into())), &p).copy;
            let count = if old { &p.old_xmp } else { &p.without_xmp };
            for (id, n, wanted) in [(crate::mtp::DISCONNECTED, 1, one), ("error-phone-timeout", 2, two)] {
                count.store(n, Ordering::Relaxed);
                let copy = gone(id);
                assert_eq!((copy.split("\n\n").count(), copy.rsplit("\n\n").next()), (4, Some(wanted)), "{copy}");
            }
            p.inside_phone.store(true, Ordering::Relaxed);
            assert!(!gone(crate::mtp::DISCONNECTED).contains(".xmp"), "{lang}: inside the phone");
        }
    }

    /// FINOP: the triangle and "partly" only when something asked was not done: an item answered
    /// Skip and a copy the user cancelled have neither; one stopped by an error has the triangle.
    #[test]
    fn the_triangle_when_something_was_not_done() {
        let i18n = crate::i18n::I18n::new("en");
        let p = crate::transfer::Progress::default();
        p.files.store(3, Ordering::Relaxed);
        p.skipped.store(1, Ordering::Relaxed);
        let end = |r: Result<(), Error>| {
            let part = super::quiet_copy(&i18n, false, ["/to/"; 2], &r, &p);
            (part.title, part.warning)
        };
        assert_eq!(end(Ok(())), ("Copy finished".to_string(), false));
        assert_eq!(end(Err(("error-cancelled", String::new()))), ("Copy cancelled".to_string(), false));
        assert_eq!(end(Err(("error-phone-disconnected", "x".into()))), ("Copy stopped".to_string(), true));
    }

    /// FINOP: the error that stops a copy is in its window, with the triangle, and not a second
    /// time in the bar at the bottom; the program closing after the copy opens no window.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_error_of_a_stopped_copy_is_said_once() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("transfer_end::tests::the_error_of_a_stopped_copy_is_said_once") {
            return;
        }
        let mut h = Harness::new(&folder("copy-stopped-once", &["a.jpg"]));
        crate::jobs_report::tests::copy_ends(&mut h, false, Err(("error-phone-disconnected", "x".into())));
        let n = h.app.notice.clone().expect("no message for the copy stopped");
        assert!(n.warning && n.title == h.app.i18n.t("transfer-copy-stopped") && n.text.contains(&crate::save_dialogs::headed(&h.app.i18n.error_md("error-phone-disconnected", "x"))), "{}", n.text);
        assert_eq!(h.app.error, None, "said in the bar too");
        // "Close EyeCanSee" answered during the copy: at its end EyeCanSee closes, no window left.
        h.key(eframe::egui::Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.notice.is_none() && !h.commands.contains(&eframe::egui::ViewportCommand::Close), "Enter did not close the message alone");
        h.app.ending.quit_after_transfer = true;
        let p = std::sync::Arc::new(crate::transfer::Progress::default());
        h.app.transfer = Some((p, false, h.app.base.clone(), h.app.dir.clone()));
        h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), Err(("error-phone-disconnected", "x".into())))).unwrap();
        h.frame(Vec::new());
        assert!(h.commands.contains(&eframe::egui::ViewportCommand::Close), "EyeCanSee did not close at the end of the copy");
        assert!(h.app.notice.is_none() && h.app.waiting.is_empty() && h.app.jobs_report.is_none(), "a window while EyeCanSee closes");
    }
}
