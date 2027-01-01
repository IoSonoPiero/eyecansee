//! The editor's Copy and Cut where eframe has no clipboard to write (GNOME on Wayland without X11,
//! `clip_keys::eframe_blind`): eframe only logged so, and the editor said "copied". The image goes by
//! our own Wayland source, as the viewer's (`copy_image`), its PNG made on a thread of its own. What
//! happened is known here: the note comes, and the part cut is covered, only once the clipboard has
//! the image; otherwise the error bar says it was not copied. By eframe it is not known, and both
//! come at once, as before.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use eframe::egui::{self, ColorImage};

use crate::App;
use crate::copy_image::{self, Failure};
use crate::edit::doc::Area;

/// Puts a PNG on the clipboard.
type Offer = Arc<dyn Fn(Arc<[u8]>) -> Result<(), String> + Send + Sync>;

/// Our own source, and the last copy on its way there.
pub(crate) struct OwnSource {
    /// The offer, and whether the compositor took it since the last frame (`wayland_set`): the
    /// tests put their own.
    offer: Offer,
    placed: fn() -> Option<bool>,
    /// The number of the last copy: one whose PNG is ready after a newer copy is not offered.
    latest: Arc<AtomicU64>,
    going: Option<Going>,
}

struct Going {
    number: u64,
    /// The image's fingerprint (`copy_image::State::editor`).
    print: u64,
    /// The page that copied it (`Window::asked`), the note it shows then, the part to cover.
    page: u64,
    note: &'static str,
    cut: Option<Area>,
    offered: bool,
}

impl Default for OwnSource {
    fn default() -> Self {
        Self { offer: Arc::new(copy_image::offer_editors), placed: || crate::copy_image_app::wayland_set(false), latest: Arc::default(), going: None }
    }
}

impl OwnSource {
    /// An image is on its way: the clipboard holds what was there before.
    pub(crate) fn going(&self) -> bool {
        self.going.is_some()
    }}

impl App {
    /// The result or the part `shown` to the clipboard, for the page and with the note given, and
    /// the part to cover. `true`: by eframe, nothing more is known; else `edit_copy_back` says it.
    /// `w`: that page, while it is open.
    pub(super) fn copy_out(&mut self, ctx: &egui::Context, shown: ColorImage, w: Option<&mut super::Window>, (page, note, cut): (u64, &'static str, Option<Area>)) -> bool {
        let print = copy_image::fingerprint_pasted(&shown);
        if !(self.copy_image.blind)() {
            self.copy_image.editor = Some(print);
            ctx.copy_image(shown);
            return true;
        }
        let source = &mut self.copy_image.own_source;
        let number = source.latest.fetch_add(1, Ordering::SeqCst) + 1;
        // The cut this one takes the place of is over: the part stays, and no Paste waits for it.
        if let (Some(before), Some(w)) = (source.going.take(), w)
            && before.page == w.asked
            && before.cut.is_some()
            && before.cut != cut
            && w.aside.cut == before.cut
        {
            w.aside.cut = None;
        }
        source.going = Some(Going { number, print, page, note, cut, offered: false });
        let (offer, latest, tx, ctx) = (source.offer.clone(), source.latest.clone(), self.tx.clone(), ctx.clone());
        crate::logging::spawn_named("edit-copy-offer", move || {
            // A fault is said: a copy on its way for ever would keep Ctrl + V from the clipboard.
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let png = copy_image::png(&crate::frames::unmultiplied(&shown));
                (latest.load(Ordering::SeqCst) == number).then(|| png.and_then(|png| offer(png.into())))
            }));
            // Not offered: a newer copy took its place.
            let Some(r) = made.unwrap_or_else(|p| Some(Err(super::fault_text(p.as_ref())))) else { return };
            if tx.send(crate::loader::Msg::EditOffered(number, r)).is_ok() {
                ctx.request_repaint();
            }
        });
        false
    }

    /// The copy `number` offered to the compositor, or not (`Msg::EditOffered`).
    pub(crate) fn on_edit_offered(&mut self, number: u64, r: Result<(), String>) {
        let source = &mut self.copy_image.own_source;
        let Some(going) = source.going.as_mut().filter(|g| g.number == number) else { return };
        let Err(e) = r else {
            going.offered = true;
            return;
        };
        log!("edit: copy not on the clipboard: {e}");
        let (page, cut) = (going.page, going.cut);
        source.going = None;
        self.error = Some(Failure::Failed(e).text(&self.i18n, crate::thumb_memory::ram()));
        if let Some(w) = self.editor.as_mut().filter(|w| w.asked == page) {
            w.cut_over(cut);
        }
    }

    /// Every frame: the image offered is on the clipboard now, said, and the part cut covered; or
    /// the viewer's took its place before it was, and nothing is.
    pub(crate) fn edit_copy_back(&mut self, ctx: &egui::Context) {
        let source = &mut self.copy_image.own_source;
        if !source.going.as_ref().is_some_and(|g| g.offered) {
            return;
        }
        let Some(placed) = (source.placed)() else { return };
        let Some(going) = source.going.take() else { return };
        if placed {
            self.copy_image.editor = Some(going.print);
        }
        let Some(w) = self.editor.as_mut().filter(|w| w.asked == going.page) else { return };
        if placed {
            w.note = Some((self.i18n.t(going.note), ctx.input(|i| i.time) + 4.0));
            going.cut.into_iter().for_each(|area| w.cover(area));
        }
        w.cut_over(going.cut);
    }
}

impl super::Window {
    /// The copy is over, of the part `cut` if it was one: what waited for it goes on.
    fn cut_over(&mut self, cut: Option<Area>) {
        if self.aside.cut == cut {
            self.aside.cut = None;
        }
        self.paste_waiting();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU8;
    use std::sync::mpsc::{self, Receiver, Sender};

    use super::*;
    use crate::actions::Act;
    use crate::audit_family_1::{Harness, own_folder};
    use crate::edit::doc::{Pt, Shape};
    use crate::edit_page::{Tool, defects};

    /// What the made-up compositor says: 0 nothing yet, 1 the image is on the clipboard, 2 never. Each test
    /// that uses it runs in a process of its own (`own_folder`).
    static PLACED: AtomicU8 = AtomicU8::new(0);

    fn placed() -> Option<bool> {
        match PLACED.swap(0, Ordering::SeqCst) {
            0 => None,
            said => Some(said == 1),
        }
    }

    type Answers = Sender<Result<(), String>>;

    /// The editor on a white picture of 400 × 300, eframe without a clipboard, and a made-up
    /// source: it answers what the test sends, and gives the test the PNG it took.
    fn editor(name: &str, tool: Tool) -> (Harness, Answers, Receiver<Arc<[u8]>>) {
        let mut h = Harness::new(&defects::white(name));
        defects::editor(&mut h, "a.png", tool);
        let ((answer, answers), (to_test, offered)) = (mpsc::channel(), mpsc::channel());
        let answers = std::sync::Mutex::new(answers);
        h.app.copy_image.blind = || true;
        h.app.copy_image.own_source.placed = placed;
        h.app.copy_image.own_source.offer = Arc::new(move |png| {
            let r = answers.lock().unwrap().recv().unwrap_or_else(|_| Err("the test is over".into()));
            r.and_then(|()| to_test.send(png).map_err(|e| e.to_string()))
        });
        (h, answer, offered)
    }

    fn page(a: &App) -> &super::super::Window {
        a.editor.as_ref().unwrap()
    }

    fn act(h: &mut Harness, act: Act) {
        h.app.act = Some(act);
        h.frame(Vec::new());
    }

    /// The objects: how many covers, patches, and which is the last.
    fn kinds(a: &App) -> Vec<&'static str> {
        page(a).doc.objects.iter().map(|o| if matches!(o.shape, Shape::Cover(_)) { "cover" } else { "patch" }).collect()
    }

    fn ctrl_v(h: &mut Harness) {
        let v = |pressed| egui::Event::Key { key: egui::Key::V, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::COMMAND };
        h.frame(vec![v(true)]);
        h.frame(vec![v(false)]);
    }

    const PART: Area = Area { centre: Pt { x: 0.0, y: 0.0 }, w: 60.0, h: 40.0, rot: 0.0 };

    /// FLACLI: the whole result goes by our own source as a PNG; "copied" comes only once the
    /// compositor has it, and until then a Ctrl + V does not read what the clipboard had before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn copied_is_said_once_it_is() {
        if own_folder("edit_page::own_source::tests::copied_is_said_once_it_is") {
            return;
        }
        let (mut h, answer, offered) = editor("own-source-copy", Tool::Select);
        let reads = std::rc::Rc::new(std::cell::Cell::new(0));
        let seen = reads.clone();
        h.app.copy_image.clipboard = Box::new(move |_| {
            seen.set(seen.get() + 1);
            None
        });
        act(&mut h, Act::EditCopy);
        h.until(|a| a.copy_image.own_source.going(), "the result on its way");
        ctrl_v(&mut h);
        assert_eq!(reads.get(), 0, "read before the copy is there");
        answer.send(Ok(())).unwrap();
        let png = offered.recv_timeout(crate::test_wait::limit(60)).expect("nothing offered");
        h.until(|a| a.copy_image.own_source.going.as_ref().is_some_and(|g| g.offered), "offered");
        let copied = h.app.i18n.t("edit-copied");
        let said = |a: &App| page(a).note.as_ref().is_some_and(|(t, _)| *t == copied);
        assert!(!said(&h.app) && h.app.copy_image.editor.is_none(), "said before it is there");
        PLACED.store(1, Ordering::SeqCst);
        h.until(|a| said(a), "said");
        let got = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(got.dimensions(), (400, 300));
        assert_eq!(h.app.copy_image.editor, Some(copy_image::fingerprint_rgba(&got)));
        ctrl_v(&mut h);
        assert_eq!((reads.get(), h.app.copy_image.own_source.going()), (1, false), "not read once it is there");
    }

    /// FLACLI: the clipboard refuses the image: the error bar says it was not copied, nothing says
    /// it was, and the part cut stays in the image. So too when the viewer's image took its place
    /// before it was there. Taken the next time, it is covered.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn refused_nothing_is_said_or_cut() {
        if own_folder("edit_page::own_source::tests::refused_nothing_is_said_or_cut") {
            return;
        }
        let (mut h, answer, offered) = editor("own-source-refused", Tool::Marquee);
        let why = Failure::Failed("refused by the test".into()).text(&h.app.i18n, 0);
        for what in [Act::EditCopy, Act::EditCut] {
            h.app.editor.as_mut().unwrap().marquee = matches!(what, Act::EditCut).then_some(PART);
            h.app.error = None;
            act(&mut h, what);
            answer.send(Err("refused by the test".into())).unwrap();
            h.until(|a| a.error.is_some(), "the error said");
            h.frame(Vec::new());
            assert_eq!(h.app.error.as_ref(), Some(&why));
            assert!(page(&h.app).note.is_none() && h.app.copy_image.editor.is_none(), "said to be copied");
            assert!(page(&h.app).doc.objects.is_empty(), "cut");
        }
        act(&mut h, Act::EditCut);
        answer.send(Ok(())).unwrap();
        h.until(|a| a.copy_image.own_source.going.as_ref().is_some_and(|g| g.offered), "offered");
        PLACED.store(2, Ordering::SeqCst);
        h.until(|a| !a.copy_image.own_source.going(), "its place taken");
        assert!(page(&h.app).note.is_none() && kinds(&h.app).is_empty(), "said or cut, and never there");
        assert_eq!(page(&h.app).marquee, Some(PART));
        act(&mut h, Act::EditCut);
        answer.send(Ok(())).unwrap();
        h.until(|a| a.copy_image.own_source.going.as_ref().is_some_and(|g| g.offered), "offered");
        assert!(offered.try_recv().is_ok(), "nothing offered");
        assert!(kinds(&h.app).is_empty(), "covered before it is there");
        PLACED.store(1, Ordering::SeqCst);
        h.until(|a| kinds(a) == ["cover"], "covered");
        assert!(page(&h.app).note.is_some() && page(&h.app).marquee.is_none());
    }

    /// A Paste right after a Cut waits for it: its patch is over the cover, not under it. Ctrl + X
    /// once more meanwhile (the key held down) is the same cut.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_paste_waits_for_the_cut() {
        if own_folder("edit_page::own_source::tests::a_paste_waits_for_the_cut") {
            return;
        }
        let (mut h, answer, _offered) = editor("own-source-paste", Tool::Marquee);
        h.app.editor.as_mut().unwrap().marquee = Some(PART);
        act(&mut h, Act::EditCut);
        act(&mut h, Act::EditCut);
        h.until(|a| a.copy_image.own_source.going(), "the part on its way");
        act(&mut h, Act::EditCut);
        act(&mut h, Act::EditPaste(None));
        assert!(kinds(&h.app).is_empty(), "pasted before the cut");
        answer.send(Ok(())).unwrap();
        h.until(|a| a.copy_image.own_source.going.as_ref().is_some_and(|g| g.offered), "offered");
        PLACED.store(1, Ordering::SeqCst);
        h.until(|a| kinds(a) == ["cover", "patch"], "cut, then pasted");
    }

    /// A Cut on its way whose place a part copied before it takes (made later): the part is not cut,
    /// and a Paste pastes the one copied. It waited for the cut for ever, without a word.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_cut_replaced_by_a_copy_is_over() {
        if own_folder("edit_page::own_source::tests::a_cut_replaced_by_a_copy_is_over") {
            return;
        }
        let (mut h, answer, _offered) = editor("own-source-replaced", Tool::Marquee);
        h.app.editor.as_mut().unwrap().marquee = Some(PART);
        act(&mut h, Act::EditCut);
        h.until(|a| a.copy_image.own_source.going(), "the cut on its way");
        let mut w = h.app.editor.take().unwrap();
        let other = Area { w: 30.0, h: 20.0, ..PART };
        let pixels = crate::edit::doc::Pixels::new(image::RgbaImage::new(30, 20));
        h.app.part_copied(&h.ctx.clone(), &mut w, (other, pixels, ColorImage::filled([30, 20], egui::Color32::RED)), None);
        h.app.editor = Some(w);
        // One for each, if both ask.
        (0..2).for_each(|_| answer.send(Ok(())).unwrap());
        h.until(|a| a.copy_image.own_source.going.as_ref().is_some_and(|g| g.offered), "offered");
        PLACED.store(1, Ordering::SeqCst);
        h.until(|a| !a.copy_image.own_source.going(), "copied");
        assert!(kinds(&h.app).is_empty(), "covered");
        act(&mut h, Act::EditPaste(None));
        assert_eq!(kinds(&h.app), ["patch"], "the Paste still waits for the cut");
    }

    /// A fault in the offer is said, and the copy is no longer on its way: Ctrl + V stayed off the
    /// clipboard for ever.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_fault_in_the_offer_is_said() {
        if own_folder("edit_page::own_source::tests::a_fault_in_the_offer_is_said") {
            return;
        }
        let (mut h, ..) = editor("own-source-fault", Tool::Select);
        h.app.copy_image.own_source.offer = Arc::new(|_| panic!("made up by the test"));
        act(&mut h, Act::EditCopy);
        h.until(|a| a.error.is_some(), "the error said");
        assert!(!h.app.copy_image.own_source.going(), "still on its way");
    }

    /// With a clipboard for eframe the image is its own, at once, and our source gets nothing;
    /// without one eframe gets nothing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn eframes_clipboard_as_before() {
        if own_folder("edit_page::own_source::tests::eframes_clipboard_as_before") {
            return;
        }
        let (mut h, answer, offered) = editor("own-source-eframe", Tool::Marquee);
        h.app.copy_image.blind = || false;
        let ctx = h.ctx.clone();
        let copy = |h: &mut Harness| {
            let done = h.app.copy_out(&ctx, ColorImage::filled([8, 6], egui::Color32::RED), None, (0, "edit-copied", None));
            let commands = ctx.output_mut(|o| std::mem::take(&mut o.commands));
            (done, commands.iter().filter(|c| matches!(c, egui::OutputCommand::CopyImage(_))).count())
        };
        assert_eq!(copy(&mut h), (true, 1));
        // Our source would answer at once.
        answer.send(Ok(())).unwrap();
        h.app.editor.as_mut().unwrap().marquee = Some(PART);
        act(&mut h, Act::EditCut);
        assert_eq!(kinds(&h.app), ["cover"], "the part covered at once");
        h.until(|a| page(a).note.is_some(), "said");
        assert!(!h.app.copy_image.own_source.going() && offered.try_recv().is_err(), "by our own source too");
        h.app.copy_image.blind = || true;
        assert_eq!(copy(&mut h), (false, 0), "by eframe too");
    }
}
