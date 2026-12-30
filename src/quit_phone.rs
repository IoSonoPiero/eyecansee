//! The window's ✕ while a copy runs. It asks first (CQ, 5/12): "Close EyeCanSee" cancels the copy,
//! and EyeCanSee closes once the file under way is finished (closed in the middle, a phone kept half
//! an operation, and a file on this computer stayed half written); "Keep copying" leaves the copy
//! going. A phone that copies or moves a file by itself cannot be stopped, and the wait for it can
//! last minutes, or never end when Windows loses the phone: the ✕ closed nothing then, and the
//! program had to be closed by force (#354, prova W5 on Windows, 27/11). So while the phone works
//! alone the ✕ asks its own question: "Close EyeCanSee" stops the wait (`mtp::leave`) and closes at
//! once (Piero, 27/11; the phone finishes its file by itself); `AT_MOST` stays as the last resort.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::{App, confirm, mtp, transfer};

/// The id of the question's modal.
pub(crate) const ID: &str = "quit-phone";

/// After "Close EyeCanSee" the program closes even with the copy still there: on Linux the phone's
/// copy is waited for as long as it is connected (mtp-rs 0.42), and on Windows a call can stay
/// for minutes.
const AT_MOST: Duration = Duration::from_secs(40);

/// What the ✕ does while a copy runs.
#[derive(Debug, PartialEq)]
pub(crate) enum Close {
    /// The copy is cancelled already: EyeCanSee closes at its end.
    AtEnd,
    /// The phone works alone: its question first.
    Ask,
    /// Any other copy: the question of the copy first (CQ).
    AskCopy,
    /// The phone's question answered already: the window closes now.
    Now,
}

/// The ✕ during a copy: `working`, a phone has been copying or moving a file by itself for some
/// seconds (`mtp::working_long`: a small file is done before, and the copy stops at its end);
/// `confirmed`, "Close EyeCanSee" was answered already to the phone's question; `cancelled`, the
/// copy is cancelled already (Cancel in its box, or "Close EyeCanSee" answered to the question of
/// the copy: both set its `cancel`), and nothing is left to ask.
pub(crate) fn on_close(working: bool, confirmed: bool, cancelled: bool) -> Close {
    match () {
        _ if confirmed => Close::Now,
        _ if working => Close::Ask,
        _ if cancelled => Close::AtEnd,
        _ => Close::AskCopy,
    }
}

/// What becomes of the file under way after "Close EyeCanSee", for the question: a copy inside
/// one storage, which Cancel removes, is removed the next time EyeCanSee opens the phone
/// (`mtp::left`); a copy of the other storage (`stays`) stays; a move leaves the file in its new place.
fn later(what: &str, stays: bool) -> &'static str {
    match what {
        "move" => "moved",
        _ if stays => "other",
        _ => "removed",
    }
}

/// What a cancel does to the file under way, for the question of the copy (`quit-copy-ask`), as
/// the copy does it (`transfer::copy_file`): the window of a copy the phone makes inside one
/// storage (`modal`) tells it as its Cancel does (`phone_copy_window`): "removed" when the phone
/// ends it and EyeCanSee removes it, "kept" for one of the other storage (`stays`); a file going to
/// a phone (`to_phone`), also a big one of that window through this computer (`through_pc`), is
/// written whole and stays ("phone"); anywhere else ("other") it stops at once and what was
/// written of it is removed (`replace::write_replacing`).
fn cut_short(modal: bool, through_pc: bool, stays: bool, to_phone: bool) -> &'static str {
    match () {
        _ if modal && !through_pc && stays => "kept",
        _ if modal && !through_pc => "removed",
        _ if to_phone || modal => "phone",
        _ => "other",
    }
}

/// The question of the copy (`cut`: a move) under way, `p`, into the place `base`: title and
/// text, and its buttons ("Close EyeCanSee", "Keep copying" or "Keep moving": FD, 5/12, its own,
/// no more those of the phone's question).
fn copy_question(i18n: &crate::i18n::I18n, p: &transfer::Progress, cut: bool, base: &str) -> ((String, String), (String, String)) {
    let what = if cut { "move" } else { "copy" };
    let through_pc = p.staging.lock().unwrap().is_some();
    let to = cut_short(p.by_phone.modal(), through_pc, p.by_phone.stays(), base.starts_with("mtp://"));
    let question = (i18n.t("quit-copy-title"), i18n.t_args("quit-copy-ask", &[("what", what), ("to", to)]));
    (question, (i18n.t("quit-copy-yes"), i18n.t_args("quit-copy-no", &[("what", what)])))
}

/// The question open at the ✕ during a copy.
#[derive(Debug, PartialEq)]
pub(crate) enum Asked {
    /// The phone works alone: what it is doing ("copy" or "move") and the file.
    Phone(String, String),
    /// Any other copy (CQ).
    Copy,
}

/// The question of the ✕ during a copy, and its answer.
#[derive(Default)]
pub(crate) struct Quit {
    /// The question open.
    pub asking: Option<Asked>,
    /// "Close EyeCanSee" answered to the phone's question: when.
    pub confirmed: Option<Instant>,
}

impl App {
    /// Every frame, before anything else looks at the ✕ (`before_frame`): the ✕ during a copy
    /// (`on_close`), and the close that comes `AT_MOST` after the answer.
    pub(crate) fn close_during_copy(&mut self, ctx: &egui::Context) {
        let Some((p, ..)) = &self.transfer else {
            self.ending.quit_phone = Quit::default();
            return;
        };
        let working = mtp::working_long();
        // The phone starts to work alone while the question of the copy is open: its question,
        // whose answer leaves the wait (#354); the other one would wait for the phone.
        if self.ending.quit_phone.asking == Some(Asked::Copy)
            && let Some((what, name)) = working.clone()
        {
            self.ending.quit_phone.asking = Some(Asked::Phone(what, name));
        }
        let asked = ctx.input(|i| i.viewport().close_requested());
        if !asked {
            // Not over a question of the other jobs, or a save waited for: these close it at their end.
            if self.ending.quit_phone.confirmed.is_some_and(|at| at.elapsed() >= AT_MOST) && !self.ending.quit_jobs.waits() {
                log!("close during a copy: the copy has not let go in {} s, closing now", AT_MOST.as_secs());
                self.quit(ctx);
            }
            return;
        }
        // The copy's own flag: `quit_after_transfer` can outlive a close that did not happen (the
        // viewer takes the ✕ back to the grid), and would make the next copy cancelled unasked.
        let cancelled = p.cancel.load(Ordering::Relaxed);
        match on_close(working.is_some(), self.ending.quit_phone.confirmed.is_some(), cancelled) {
            Close::Now => log!("close during a copy: asked again after the answer, closing now"),
            Close::Ask => {
                log!("close during a copy the phone makes alone: asking first");
                self.ending.quit_phone.asking = working.map(|(what, name)| Asked::Phone(what, name));
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            Close::AskCopy => {
                log!("close during a copy: asking first");
                self.ending.quit_phone.asking = Some(Asked::Copy);
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            // Closed in the middle, a phone kept half an operation and the next session got its
            // leftovers ("Transaction ID mismatch", until it was plugged in again).
            Close::AtEnd => {
                log!("close during a copy cancelled already: closing at its end");
                p.cancel.store(true, Ordering::Relaxed);
                self.ending.quit_after_transfer = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
    }

    /// The question of the ✕ during a job (a copy, a conversion: CC), `question` its title and
    /// text, with `yes` ("Close EyeCanSee") and `no` ("Keep copying"), the one highlighted (Enter,
    /// and Esc too), under the triangle (FD). `Some(true)`: Close EyeCanSee; `Some(false)`: the
    /// other; `None`: still open.
    pub(crate) fn quit_question(&mut self, ctx: &egui::Context, question: (String, String), (yes, no): (String, String)) -> Option<bool> {
        let answer = confirm::answer(ctx, &mut self.key_answer, ID);
        let answer = confirm::yes_no(ctx, ID, confirm::Ask::warning(question.0, question.1), yes, true, no, answer, true);
        // The close comes in the next frame: over the editor its ✕ was taken for the end of a typing,
        // and EyeCanSee stayed open.
        if answer.is_some() {
            confirm::keyboard_off_buttons(ctx);
        }
        answer
    }

    /// The copy `p` cancelled, and EyeCanSee closed at its end (`on_pasted`).
    fn quit_at_end(&mut self, p: &transfer::Progress) {
        p.cancel.store(true, Ordering::Relaxed);
        self.ending.quit_after_transfer = true;
    }

    /// The question of the ✕ during a copy: the phone's while it works alone, the copy's otherwise.
    /// "Close EyeCanSee": the copy is cancelled; while the phone works alone the wait for it is
    /// left and the program closes at once, otherwise when the copy lets go. "Keep waiting" ("Keep
    /// copying" in the copy's question; the one highlighted, and Esc): nothing changes.
    pub(crate) fn quit_phone_window(&mut self, ctx: &egui::Context) {
        let (Some((p, cut, base, _)), Some(asked)) = (&self.transfer, &self.ending.quit_phone.asking) else { return };
        let phone = matches!(asked, Asked::Phone(..));
        let (question, (yes, no)) = match asked {
            Asked::Phone(what, name) => {
                let text = self.i18n.t_args("quit-phone-ask", &[("what", what), ("name", &crate::save_dialogs::md(name)), ("later", later(what, p.by_phone.stays()))]);
                ((self.i18n.t("quit-phone-title"), text), (self.i18n.t("quit-phone-yes"), self.i18n.t("quit-phone-no")))
            }
            Asked::Copy => copy_question(&self.i18n, p, *cut, base),
        };
        let p = p.clone();
        match self.quit_question(ctx, question, (yes, no)) {
            Some(true) if phone => {
                log!("close during a copy the phone makes alone: closing, the wait for the phone left");
                self.quit_at_end(&p);
                mtp::leave();
                self.ending.quit_phone = Quit { asking: None, confirmed: Some(Instant::now()) };
                // At once, as the question says (Piero, 27/11: it went on copying up to `AT_MOST`).
                self.quit(ctx);
            }
            Some(true) => {
                log!("close during a copy: cancelling it, closing at its end");
                self.quit_at_end(&p);
                self.ending.quit_phone.asking = None;
            }
            Some(false) => self.ending.quit_phone.asking = None,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eframe::egui::{Key, ViewportCommand};

    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// C1 (#354): the question says that a copy inside one storage is removed later, not for a
    /// move or a copy to the other storage, which stay; in both languages.
    #[test]
    fn c1_the_question_says_what_becomes_of_the_file() {
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let ask = |what: &str, stays: bool| i18n.t_args("quit-phone-ask", &[("what", what), ("name", "a.mp4"), ("later", later(what, stays))]);
            let (removed, stays) = (ask("copy", false), ask("copy", true));
            let said = |text: &str| text.contains(["removes the copy", "toglie la copia"][usize::from(lang == "it")]);
            assert!(said(&removed), "{lang}: {removed}");
            for (what, kept) in [("copy", true), ("move", false), ("move", true)] {
                assert!(!said(&ask(what, kept)), "{lang}: {what}, stays {kept}");
            }
            assert!(stays.contains(["may then stay", "può restare"][usize::from(lang == "it")]), "{lang}: {stays}");
            // Audit 30/12 N48.d3 (D529): a move leaves no copy.
            let moved = ask("move", true);
            assert!(moved.contains(["the file is then in its new place.", "in quel caso il file si trova nel posto nuovo."][usize::from(lang == "it")]), "{lang}: {moved}");
        }
    }

    #[test]
    fn what_the_x_does_during_a_copy() {
        assert_eq!(on_close(false, false, false), Close::AskCopy, "a copy as any other, or a small file the phone ends at once: asked first (CQ)");
        assert_eq!(on_close(false, false, true), Close::AtEnd, "cancelled already (Cancel, or Close EyeCanSee answered): closed at its end");
        assert_eq!(on_close(true, false, false), Close::Ask, "the phone works alone");
        assert_eq!(on_close(true, false, true), Close::Ask, "the phone works alone, the copy cancelled: the wait can still be left");
        assert_eq!(on_close(true, true, true), Close::Now, "asked and answered already");
        assert_eq!(on_close(false, true, true), Close::Now);
    }

    /// CQ: the question of the copy says what a cancel does to the file under way, as the copy
    /// does it (`cut_short`), for a copy and a move, in both languages. FD (5/12): the six texts
    /// Piero chose (`bozze/finestre-domanda-testi.md`), word for word, under "Close EyeCanSee?",
    /// with "Keep copying" or "Keep moving", no more the phone's "Keep waiting".
    #[test]
    fn cq_the_question_says_what_becomes_of_the_file_under_way() {
        assert_eq!(cut_short(false, false, false, false), "other", "a disk, a USB stick, a server");
        assert_eq!(cut_short(false, false, false, true), "phone", "to a phone");
        assert_eq!(cut_short(true, false, false, true), "removed", "inside one storage of a phone");
        assert_eq!(cut_short(true, false, true, true), "kept", "to the other storage, a small one");
        assert_eq!(cut_short(true, true, false, true), "phone", "to the other storage through this computer");
        let texts = [
            ("en", "move", "phone", "**A move is still in progress.**\n\nIf you close now, the move **is cancelled**:\n- what has already arrived **stays**\n- a file the phone is already receiving **is finished and stays**\n- the originals not yet removed **stay where they were**\n\nEyeCanSee closes **as soon as the move has stopped**."),
            ("en", "move", "other", "**A move is still in progress.**\n\nIf you close now, the move **is cancelled**:\n- what has already arrived **stays**\n- the file cut short **is removed**\n- the originals not yet removed **stay where they were**"),
            ("en", "copy", "phone", "**A copy is still in progress.**\n\nIf you close now, the copy **is cancelled**:\n- the files already copied **stay**\n- a file the phone is already receiving **is finished and stays**: a phone must receive a file whole\n\nEyeCanSee closes **as soon as the copy has stopped**."),
            ("en", "copy", "removed", "**A copy is still in progress.**\n\nIf you close now, the copy **is cancelled**:\n- the files already copied **stay**\n- the phone **finishes the file it is copying**, then EyeCanSee **removes that copy**\n\nEyeCanSee closes **as soon as the copy has stopped**."),
            ("en", "copy", "kept", "**A copy is still in progress.**\n\nIf you close now, the copy **is cancelled**:\n- the files already copied **stay**\n- the phone **finishes the file it is copying**, which **stays**\n\nEyeCanSee closes **as soon as the copy has stopped**."),
            ("en", "copy", "other", "**A copy is still in progress.**\n\nIf you close now, the copy **is cancelled**:\n- the files already copied **stay**\n- the file cut short **is removed**"),
            ("it", "move", "phone", "**Uno spostamento è ancora in corso.**\n\nSe chiudi adesso, lo spostamento **viene interrotto**:\n- ciò che è già arrivato **resta**\n- un file che il telefono sta già ricevendo **viene finito e resta**\n- gli originali non ancora tolti **restano dove erano**\n\nEyeCanSee si chiude **appena lo spostamento si è fermato**."),
            ("it", "move", "other", "**Uno spostamento è ancora in corso.**\n\nSe chiudi adesso, lo spostamento **viene interrotto**:\n- ciò che è già arrivato **resta**\n- il file a metà **viene tolto**\n- gli originali non ancora tolti **restano dove erano**"),
            ("it", "copy", "phone", "**Una copia è ancora in corso.**\n\nSe chiudi adesso, la copia **viene interrotta**:\n- i file già copiati **restano**\n- un file che il telefono sta già ricevendo **viene finito e resta**: il telefono deve riceverlo intero\n\nEyeCanSee si chiude **appena la copia si è fermata**."),
            ("it", "copy", "removed", "**Una copia è ancora in corso.**\n\nSe chiudi adesso, la copia **viene interrotta**:\n- i file già copiati **restano**\n- il telefono **finisce il file in corso**, poi EyeCanSee **toglie quella copia**\n\nEyeCanSee si chiude **appena la copia si è fermata**."),
            ("it", "copy", "kept", "**Una copia è ancora in corso.**\n\nSe chiudi adesso, la copia **viene interrotta**:\n- i file già copiati **restano**\n- il telefono **finisce il file in corso**, che **resta**\n\nEyeCanSee si chiude **appena la copia si è fermata**."),
            ("it", "copy", "other", "**Una copia è ancora in corso.**\n\nSe chiudi adesso, la copia **viene interrotta**:\n- i file già copiati **restano**\n- il file a metà **viene tolto**"),
        ];
        for (lang, what, to, text) in texts {
            let i18n = crate::i18n::I18n::new(lang);
            assert_eq!(i18n.t_args("quit-copy-ask", &[("what", what), ("to", to)]), text, "{lang} {what} {to}");
        }
        // A move into one storage of a phone, or to its other one, is said as any other move.
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let ask = |what: &str, to: &str| i18n.t_args("quit-copy-ask", &[("what", what), ("to", to)]);
            assert_eq!(ask("move", "removed"), ask("move", "other"), "{lang}");
            assert_eq!(ask("move", "kept"), ask("move", "other"), "{lang}");
            let say = |en: &str, it: &str| if lang == "it" { it.to_string() } else { en.to_string() };
            assert_eq!(i18n.t("quit-copy-title"), say("Close EyeCanSee?", "Chiudere EyeCanSee?"));
            let no = |what: &str| i18n.t_args("quit-copy-no", &[("what", what)]);
            assert_eq!((no("copy"), no("move")), (say("Keep copying", "Continua la copia"), say("Keep moving", "Continua lo spostamento")));
            assert_eq!(i18n.t("quit-copy-yes"), i18n.t("quit-phone-yes"), "{lang}");
            assert_eq!(i18n.t("quit-phone-no"), say("Keep waiting", "Continua ad aspettare"), "{lang}: the phone's question as it was");
        }
    }

    /// The app with a copy (`cut`: a move) between two folders of this computer under way.
    fn copying_here(name: &str, cut: bool) -> (Harness, Arc<crate::transfer::Progress>) {
        let mut h = Harness::new(&folder(name, &["a.png"]));
        let p = Arc::new(crate::transfer::Progress::default());
        p.files_total.store(3, Ordering::Relaxed);
        p.total.store(3 << 30, Ordering::Relaxed);
        let _ = p.started.set(Instant::now());
        h.app.transfer = Some((p.clone(), cut, h.app.base.clone(), format!("{}dest/", h.app.dir)));
        h.frame(Vec::new());
        (h, p)
    }

    /// D16D (Piero, 24/12): "Close EyeCanSee" during a real paste. The file under way goes before the
    /// program closes, its hidden name too, and the original stays.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn d16d_the_x_during_a_paste_leaves_no_hidden_file() {
        if own_folder("quit_phone::tests::d16d_the_x_during_a_paste_leaves_no_hidden_file") {
            return;
        }
        for cut in [false, true] {
            let from = folder(&format!("quit-paste-from-{cut}"), &[]);
            let to = folder(&format!("quit-paste-to-{cut}"), &["there.png"]);
            // The copy waits half way (`HALF_WAY`) until it is told to stop.
            const SIZE: u64 = 8 << 20;
            std::fs::File::create(from.join("big.mp4")).unwrap().set_len(SIZE).unwrap();
            let mut h = Harness::new(&to);
            let path = |f: &std::path::Path| format!("{}big.mp4", crate::source::open(&f.to_string_lossy()).unwrap().dir);
            let clip = transfer::Clip { op: h.app.loader.as_ref().unwrap().store(), base: h.app.base.clone(), paths: vec![path(&from)], cut, text: String::new() };
            let p = Arc::new(transfer::Progress::default());
            let dest = transfer::Dest { op: h.app.loader.as_ref().unwrap().store(), base: "another-place://".into(), dir: h.app.dir.clone(), home: false };
            h.app.transfer = Some((p.clone(), cut, h.app.base.clone(), h.app.dir.clone()));
            let go = Arc::new(tokio::sync::Semaphore::new(0));
            crate::source::HALF_WAY.sync_scope(go.clone(), || h.app.loader.as_ref().unwrap().paste(clip, dest, Default::default(), p.clone()));
            let names = || std::fs::read_dir(&to).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
            h.until(|_| names().iter().any(|n| crate::trash::is_paste(n)) && p.done.load(Ordering::Relaxed) > 0, "the hidden file");
            assert!(!h.close() && h.app.ending.quit_phone.asking.is_some(), "no question");
            h.frame(Vec::new());
            h.key(Key::ArrowLeft);
            h.key(Key::Enter);
            let mut closed = h.commands.contains(&ViewportCommand::Close);
            let wait = crate::test_wait::Wait::new();
            while !closed && !wait.over() {
                h.frame(Vec::new());
                closed = h.commands.contains(&ViewportCommand::Close);
                // Told to stop: the copy goes on, and finds it out.
                if p.cancel.load(Ordering::Relaxed) {
                    go.close();
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(closed && p.cancel.load(Ordering::Relaxed), "not closed");
            assert_eq!(names(), ["there.png"], "cut {cut}: left in the destination");
            assert_eq!(std::fs::metadata(from.join("big.mp4")).unwrap().len(), SIZE);
        }
    }

    /// CQ (5/12): the ✕ during a copy that goes through this computer (a disk, a USB stick, a
    /// server, the two storages of a phone) cancelled it and closed at its end without a word. It
    /// asks first (FD: "Close EyeCanSee?", with its own buttons). "Keep copying"
    /// (highlighted, and Esc): the copy goes on, and at its end the program stays. "Close
    /// EyeCanSee": cancelled, and closed once the copy lets go, as before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn cq_the_x_asks_during_a_copy_through_the_computer() {
        if own_folder("quit_phone::tests::cq_the_x_asks_during_a_copy_through_the_computer") {
            return;
        }
        crate::mtp::stay();
        let closes = |h: &Harness| h.commands.contains(&ViewportCommand::Close);
        let (mut h, p) = copying_here("quit-copy-wait", false);
        let state = |h: &Harness, p: &crate::transfer::Progress| (h.app.ending.quit_phone.asking.is_some(), p.cancel.load(Ordering::Relaxed), h.app.ending.quit_after_transfer);
        assert!(!h.close(), "the window closed during the copy");
        assert_eq!(state(&h, &p), (true, false, false), "the ✕ asks, and cancels nothing yet");
        h.frame(Vec::new());
        assert!(h.ctx.memory(|m| m.top_modal_layer()).is_some_and(crate::window_keys::modal(ID)), "the question is not on top");
        // The keys of a window that asks in the Keys button, and the guide on copying.
        assert!(h.app.asking(), "the question not counted as a window that asks");
        assert_eq!(h.app.help_spot(&h.ctx), "help:copy-move");
        // Enter presses the button highlighted, Keep copying; Esc the same. The ✕ again asks again.
        for key in [Key::Enter, Key::Escape] {
            h.key(key);
            h.frame(Vec::new());
            assert_eq!(state(&h, &p), (false, false, false), "{key:?}: keep waiting");
            assert!(!h.close(), "{key:?}: the window closed");
            assert!(h.app.ending.quit_phone.asking.is_some(), "{key:?}: the ✕ again did not ask");
            h.frame(Vec::new());
        }
        h.key(Key::Escape);
        // The copy ends: the program stays open.
        h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), Ok(()))).unwrap();
        h.until(|a| a.transfer.is_none(), "the copy ended");
        assert!(!closes(&h) && !h.app.ending.quit_after_transfer, "the program closed at the end of the copy after Keep copying");
        h.frame(Vec::new());
        assert!(!closes(&h) && h.app.ending.quit_phone.asking.is_none());
        // A copy after a close that did not happen (the viewer took it back to the grid, the flag
        // left on) asks too: it is not cancelled unasked.
        let p = Arc::new(crate::transfer::Progress::default());
        h.app.transfer = Some((p.clone(), false, h.app.base.clone(), h.app.dir.clone()));
        h.app.ending.quit_after_transfer = true;
        assert!(!h.close() && h.app.ending.quit_phone.asking.is_some(), "the next copy: no question");
        h.key(Key::Escape);

        // A move: Close EyeCanSee, the other button, cancels it and closes at its end, not before
        // (closed in the middle, a file cut short would stay half written).
        let (mut h, p) = copying_here("quit-copy-close", true);
        assert!(!h.close() && h.app.ending.quit_phone.asking.is_some(), "a move: no question");
        h.frame(Vec::new());
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        let mut sent = h.commands.clone();
        h.frame(Vec::new());
        sent.extend(h.commands.iter().cloned());
        assert_eq!(state(&h, &p), (false, true, true), "Close EyeCanSee: the move cancelled, closing at its end");
        assert!(!sent.contains(&ViewportCommand::Close), "closed before the move let go: {sent:?}");
        // A ✕ while it lets go: no question again, and still not closed in the middle.
        assert!(!h.close() && h.app.ending.quit_phone.asking.is_none(), "asked again after the answer");
        h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), Err(("error-cancelled", String::new())))).unwrap();
        h.frame(Vec::new());
        assert!(closes(&h), "not closed when the move let go");
        assert!(h.close(), "the window held the close after the move let go");
    }

    /// A copy between two folders of this computer under way in `h`, as `copying_here`.
    fn copy_under(h: &mut Harness) -> Arc<crate::transfer::Progress> {
        let p = Arc::new(crate::transfer::Progress::default());
        p.files_total.store(3, Ordering::Relaxed);
        p.total.store(3 << 30, Ordering::Relaxed);
        let _ = p.started.set(Instant::now());
        h.app.transfer = Some((p.clone(), false, h.app.base.clone(), format!("{}dest/", h.app.dir)));
        h.frame(Vec::new());
        p
    }

    /// The ✕ during the copy, "Close EyeCanSee", and the copy lets go: EyeCanSee sends its close.
    fn close_at_the_end(h: &mut Harness, what: &str) {
        let p = copy_under(h);
        assert!(!h.close() && h.app.ending.quit_phone.asking == Some(Asked::Copy), "{what}: the ✕ did not ask");
        h.frame(Vec::new());
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert!(p.cancel.load(Ordering::Relaxed) && h.app.ending.quit_after_transfer, "{what}: Close EyeCanSee not answered");
        h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), Err(("error-cancelled", String::new())))).unwrap();
        h.until(|a| a.transfer.is_none(), "the copy let go");
        assert!(h.commands.contains(&ViewportCommand::Close), "{what}: no close at the end of the copy");
    }

    /// CQ2 (Piero's test of 5/12, `Moth.jpg` open in the viewer, a copy from the phone): "Close
    /// EyeCanSee" cancelled the copy, and at its end the close went back to the grid, EyeCanSee
    /// open: the close the program sends comes back as a ✕, which over the viewer goes one step
    /// back ("The window's ✕ goes back to the grid", on at first). It closes EyeCanSee, over the
    /// viewer, the editor and "Save in another format"; a turned image not saved is still asked
    /// about first, and Cancel there keeps EyeCanSee open: the next ✕ goes back one step again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn cq2_close_eyecansee_closes_it_over_the_viewer() {
        if own_folder("quit_phone::tests::cq2_close_eyecansee_closes_it_over_the_viewer") {
            return;
        }
        crate::mtp::stay();
        let mut h = Harness::new(&folder("quit-copy-viewer", &["a.png"]));
        assert!(h.app.settings.close_to_grid, "the ✕ goes back to the grid, as at first");
        h.app.activate(0);
        h.until(|a| a.zoom_of == Some(0), "a.png shown");
        close_at_the_end(&mut h, "the viewer");
        assert!(h.close(), "the close at the end of the copy held back over the viewer");
        assert!(h.app.viewing.is_some(), "the close at the end of the copy closed the viewer");

        // Over the editor: the editor closes, then EyeCanSee.
        let mut h = Harness::new(&folder("quit-copy-editor", &["a.png"]));
        let a = h.app.files()[0].path.clone();
        h.app.open_editor(Some(a), crate::edit_page::Tool::Select);
        h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the editor's picture read");
        h.frame(Vec::new());
        h.app.quit(&h.ctx);
        assert!(!h.close() && h.app.editor.is_none(), "the editor did not close");
        h.until(|a| a.ending.quit_after_editor.is_none(), "the editor closed");
        assert!(h.commands.contains(&ViewportCommand::Close), "EyeCanSee not closed after the editor");
        assert!(h.close(), "the close after the editor held back");

        // Over "Save in another format", from the viewer: the window closes with the page.
        let mut h = Harness::new(&folder("quit-copy-convert", &["a.png"]));
        h.app.activate(0);
        h.until(|a| a.zoom_of == Some(0), "a.png shown");
        h.app.act = Some(crate::actions::Act::Convert(None));
        h.frame(Vec::new());
        assert!(h.app.convert.is_some(), "Save in another format not open");
        h.app.quit(&h.ctx);
        assert!(h.close(), "the close held back by Save in another format");

        // A turned image not saved: asked first; Cancel, and EyeCanSee stays as it was.
        let mut h = crate::audit_family_1::turned_middle("quit-copy-turned");
        close_at_the_end(&mut h, "a turned image");
        assert!(!h.close(), "closed without asking about the turned image");
        assert!(matches!(h.app.after_turn, Some(crate::save_dialogs::After::Quit)), "not asked before closing EyeCanSee");
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(h.app.after_turn.is_none() && h.app.ending.quitting.is_none() && !h.app.ending.quit_after_transfer, "Cancel: still closing");
        assert!(!h.close() && h.app.viewing.is_some(), "the next ✕ closed EyeCanSee");
        assert!(matches!(h.app.after_turn, Some(crate::save_dialogs::After::Close)), "the next ✕ does not go back to the grid");
        h.key(Key::Escape);
    }

    /// FD (5/12): the question of the copy as Piero chose it, in the window drawn: "Close
    /// EyeCanSee?" at the right of the triangle, the first sentence and the list, "Keep copying"
    /// filled with blue at the right of "Close EyeCanSee", which is not; in a move "Keep moving".
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn fd_the_close_question_as_chosen() {
        if own_folder("quit_phone::tests::fd_the_close_question_as_chosen") {
            return;
        }
        crate::mtp::stay();
        for (cut, name) in [(false, "fd-close-copy"), (true, "fd-close-move")] {
            let (mut h, _p) = copying_here(name, cut);
            assert!(!h.close() && h.app.ending.quit_phone.asking == Some(Asked::Copy), "{name}: the ✕ did not ask");
            h.keep_painted = true;
            // Until the window has faded in: its colours whole.
            for _ in 0..30 {
                h.frame(Vec::new());
            }
            let what = if cut { "move" } else { "copy" };
            let (title, yes, no) = (h.app.i18n.t("quit-copy-title"), h.app.i18n.t("quit-copy-yes"), h.app.i18n.t_args("quit-copy-no", &[("what", what)]));
            assert!(crate::ask_look::tests::triangle_left_of(&h, &title), "{name}: no triangle at the left of {title:?}");
            let lead = crate::save_dialogs::plain(crate::ask_look::lead(&h.app.i18n.t_args("quit-copy-ask", &[("what", what), ("to", "other")])).0);
            assert!(h.visible(&lead), "{name}: {lead:?} not seen");
            let blue = crate::theme::solid(&h.ctx.global_style().visuals);
            let (close, keep) = (crate::ask_look::tests::frame_of(&h, &yes), crate::ask_look::tests::frame_of(&h, &no));
            assert_eq!(keep.fill, blue, "{name}: {no:?} not filled");
            assert_ne!(close.fill, blue, "{name}: {yes:?} filled");
            assert!(close.rect.right() < keep.rect.left(), "{name}: the buttons out of their order");
            h.key(Key::Escape);
        }
    }

    /// The app with a paste the phone copies inside one storage, one file of 6 GB under way.
    fn pasting(name: &str) -> (Harness, Arc<crate::transfer::Progress>) {
        let mut h = Harness::new(&folder(name, &["a.png"]));
        let p = Arc::new(crate::transfer::Progress::default());
        p.by_phone.decide(true, false);
        p.files_total.store(1, Ordering::Relaxed);
        p.total.store(6 << 30, Ordering::Relaxed);
        p.by_phone.begin("big.mp4", 6 << 30);
        let _ = p.started.set(Instant::now());
        h.app.transfer = Some((p.clone(), false, "mtp://TESTPHONE/".into(), "Internal storage/Download/".into()));
        h.frame(Vec::new());
        (h, p)
    }

    /// #354 (prova W5 on Windows, 27/11): while EyeCanSee waited for the phone to end a copy the
    /// ✕ only cancelled the copy and waited for its end, which did not come: the program was
    /// closed by force. While the phone works alone the ✕ asks. "Keep waiting" (highlighted) and
    /// Esc change nothing; "Close EyeCanSee" cancels the copy, leaves the wait for the phone and
    /// closes at once, without waiting for the copy (a second ✕ too). With a copy as any other the
    /// ✕ asks the question of the copy (CQ).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_x_asks_while_the_phone_copies_alone() {
        if own_folder("quit_phone::tests::the_x_asks_while_the_phone_copies_alone") {
            return;
        }
        crate::mtp::stay();
        let (mut h, p) = pasting("quit-phone-other");
        assert!(!h.close() && h.app.ending.quit_phone.asking == Some(Asked::Copy), "no phone at work: the question of the copy (CQ), and the window stays");
        assert!(!p.cancel.load(Ordering::Relaxed) && !h.app.ending.quit_after_transfer, "the copy cancelled before the answer");
        // The phone starts to work alone with that question open: its question takes the place.
        let _working = crate::mtp::copying_for_tests("Internal storage/DCIM/big.mp4", 40);
        h.frame(Vec::new());
        assert!(matches!(h.app.ending.quit_phone.asking, Some(Asked::Phone(..))), "the question of the copy stayed with the phone at work");
        drop(_working);

        let (mut h, p) = pasting("quit-phone");
        // A file the phone has just been given (a photo is done in less): the question of the copy.
        let just = crate::mtp::copying_for_tests("Internal storage/DCIM/small.jpg", 0);
        assert!(!h.close() && h.app.ending.quit_phone.asking == Some(Asked::Copy), "a file just given to the phone: the question of the copy");
        assert!(!p.cancel.load(Ordering::Relaxed) && !h.app.ending.quit_after_transfer, "the copy cancelled before the answer");
        drop(just);
        h.key(Key::Escape);
        let _working = crate::mtp::copying_for_tests("Internal storage/DCIM/big.mp4", 40);
        let state = |h: &Harness, p: &crate::transfer::Progress| (h.app.ending.quit_phone.asking.is_some(), p.cancel.load(Ordering::Relaxed), crate::mtp::leaving(), h.app.ending.quit_after_transfer);
        assert!(!h.close(), "the window closed with the phone at work");
        assert_eq!(state(&h, &p), (true, false, false, false), "the ✕ asks, and nothing else yet");
        h.frame(Vec::new());
        assert!(h.ctx.memory(|m| m.top_modal_layer()).is_some_and(crate::window_keys::modal(ID)), "the question is not on top of the copy window");
        // Enter presses the button highlighted, Keep waiting; Esc the same.
        for key in [Key::Enter, Key::Escape] {
            h.key(key);
            h.frame(Vec::new());
            assert_eq!(state(&h, &p), (false, false, false, false), "{key:?}: keep waiting");
            assert!(!h.close());
            h.frame(Vec::new());
        }
        // Close EyeCanSee, the other button: closed at once (Piero, 27/11), in the frame of the
        // answer or the one after it (`Harness::commands` holds a frame's only; audit voce 34 of
        // 27/11: the test looked at the frame after and passed proving nothing).
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        let mut sent = h.commands.clone();
        h.frame(Vec::new());
        sent.extend(h.commands.iter().cloned());
        assert_eq!(state(&h, &p), (false, true, true, true), "Close EyeCanSee: the copy cancelled, the wait left, closing");
        assert!(sent.contains(&ViewportCommand::Close), "Close EyeCanSee did not close at once: {sent:?}");
        // The close that follows is not held back for the copy.
        assert!(h.close(), "the window did not close after Close EyeCanSee");
        // The time is up with the copy still there: the window is told to close.
        h.app.ending.quit_phone.confirmed = Instant::now().checked_sub(AT_MOST);
        h.frame(Vec::new());
        assert!(h.commands.contains(&ViewportCommand::Close), "not closed {} s after the answer", AT_MOST.as_secs());
        assert!(h.close(), "the ✕ after the answer did not close the window");
        crate::mtp::stay();
    }

    /// "Close EyeCanSee" to the phone at work alone closed at once, also over a file being saved
    /// elsewhere, cut off. That one asks then: Keep saving stays open, the phone's time over too;
    /// Close EyeCanSee waits for it, and nothing asks again meanwhile.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_save_elsewhere_is_waited_for() {
        if own_folder("quit_phone::tests::a_save_elsewhere_is_waited_for") {
            return;
        }
        crate::mtp::stay();
        let closes = |h: &Harness| h.commands.contains(&ViewportCommand::Close);
        let (mut h, _p) = pasting("quit-phone-saving");
        let _working = crate::mtp::copying_for_tests("Internal storage/DCIM/big.mp4", 40);
        // Made up: its end is told below.
        let (base, path) = ("sftp://someone@server.invalid/", "up/a.png");
        h.app.saving.begin(base, path);
        for keep in [true, false] {
            assert!(!h.close() && matches!(h.app.ending.quit_phone.asking, Some(Asked::Phone(..))), "the phone's question did not come");
            h.frame(Vec::new());
            h.key(Key::ArrowLeft);
            h.key(Key::Enter);
            assert!(closes(&h), "Close EyeCanSee to the phone's question");
            assert!(!h.close() && h.app.ending.quit_jobs.asking, "closed over the file being saved");
            // The time of the phone is up, the question open.
            h.app.ending.quit_phone.confirmed = Instant::now().checked_sub(AT_MOST);
            h.frame(Vec::new());
            assert!(!closes(&h), "closed under the question");
            if keep {
                h.key(Key::Escape);
                for _ in 0..3 {
                    h.frame(Vec::new());
                    assert!(!closes(&h) && !h.app.ending.quit_jobs.asking, "Keep saving: closing, or asked again");
                }
            }
        }
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        // The copy lets go: the file is still waited for.
        h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), Err(("error-cancelled", String::new())))).unwrap();
        h.until(|a| a.transfer.is_none(), "the copy let go");
        for _ in 0..3 {
            assert!(!closes(&h) && !h.app.ending.quit_jobs.asks(), "closed over the file being saved, or asked again");
            h.frame(Vec::new());
        }
        h.app.tx.send(crate::loader::Msg::Replaced(base.into(), path.into(), Ok(()))).unwrap();
        h.until(|a| a.saving.is_empty(), "the file saved");
        if !closes(&h) {
            h.frame(Vec::new());
        }
        assert!(closes(&h) && h.close(), "not closed once the file was saved");
        crate::mtp::stay();
    }
}
