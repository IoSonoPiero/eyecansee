//! While something is not saved, or a Save is being written, the desktop is asked to hold back the
//! end of the session (log out, shut down, restart) through the portal, and is told why: GNOME ends
//! EyeCanSee without asking its window to close, and a turned photo or the editor's changes went
//! without a word (X11PER). GNOME then names EyeCanSee and the reason in its own question, where the
//! user cancels or goes on. Let go as soon as nothing is left to save, as the window closes, and by
//! the portal when the process ends. No portal: nothing is held, as before. Linux only.
//!
//! The frame only says what there is (`App::hold_log_out`), and the saves as they begin and end
//! (`save_end`), also with no frame drawn; a task of its own talks to the portal (`start`).

use std::collections::HashMap;
use std::sync::LazyLock;

use tokio::sync::watch;
use zbus::{OwnedObjectPath, Variant};

use crate::App;

/// The portal's flag for the end of the session.
const LOG_OUT: u32 = 1;
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const DESKTOP: &str = "/org/freedesktop/portal/desktop";

/// What there is to save, as last said.
#[derive(Default)]
struct Now {
    unsaved: bool,
    /// The language of the two texts: changes not saved, a file being saved.
    lang: &'static str,
    texts: [String; 2],
}

impl Now {
    /// Why the session is held, in the user's language; `None`: it is not.
    fn why(&self) -> Option<&String> {
        let [unsaved, saving] = &self.texts;
        if self.unsaved { Some(unsaved) } else { crate::save_end::any().then_some(saving) }
    }
}

static NOW: LazyLock<watch::Sender<Now>> = LazyLock::new(Default::default);

/// A save has begun or ended.
pub(crate) fn saves_changed() {
    NOW.send_modify(|_| {});
}

/// The window closes: what is not saved is not kept any more; a save under way still is.
pub(super) fn closing() {
    NOW.send_modify(|now| now.unsaved = false);
}

/// Why the session would be held now.
#[cfg(test)]
pub(crate) fn why() -> Option<String> {
    NOW.borrow().why().cloned()
}

impl App {
    /// At the end of every frame.
    pub(crate) fn hold_log_out(&self) {
        let (unsaved, lang) = (self.anything_unsaved(), self.i18n.code);
        NOW.send_if_modified(|now| {
            if (now.unsaved, now.lang) == (unsaved, lang) {
                return false;
            }
            let texts = ["log-out-unsaved", "log-out-saving"].map(|id| self.i18n.t(id));
            *now = Now { unsaved, lang, texts };
            true
        });
    }

    /// Changes that closing EyeCanSee would lose: a turn, also with its Save still being prepared, the
    /// editor's, those to the pages of a PDF. Not what "Don't save" has given up already, nor what is
    /// being written (`save_end`).
    fn anything_unsaved(&self) -> bool {
        #[cfg(feature = "pdf")]
        if self.pdf_pages_unsaved() {
            return true;
        }
        let turned = self.turn_unsaved() && !self.ending.quit_dropped_turn;
        turned || self.save_being_prepared() || self.editor.as_ref().is_some_and(|w| w.changed())
    }
}

/// The task that holds the session back, for as long as EyeCanSee runs. Until there is something to
/// save the desktop is not even looked for.
pub(crate) fn start(rt: &tokio::runtime::Runtime) {
    rt.spawn(async {
        if NOW.subscribe().wait_for(|now| now.why().is_some()).await.is_err() {
            return;
        }
        let app_id = crate::window_options::app_id(std::env::var("FLATPAK_ID").ok());
        let held = async { follow(&zbus::Connection::session().await?, &app_id).await };
        if let Err(e) = held.await {
            log!("log out not held back: {e}");
        }
    });
}

/// Holds the session back while there is a reason, a new one in place of the old; ends only when
/// the desktop has no such portal.
async fn follow(conn: &zbus::Connection, app_id: &str) -> zbus::Result<()> {
    // GNOME names only the programs it knows. Started from a terminal or from another program,
    // EyeCanSee would be nobody: told here, before any other call. A Flatpak is known already, and is
    // refused, as where the portal is older or EyeCanSee is not in the menu.
    let nothing: HashMap<&str, Variant> = HashMap::new();
    if let Err(e) = conn.call_method(Some(PORTAL), DESKTOP, Some("org.freedesktop.host.portal.Registry"), "Register", &(app_id, nothing)).await {
        log!("log out: {app_id} not registered: {e}");
    }
    let mut now = NOW.subscribe();
    let mut held: Option<(String, OwnedObjectPath)> = None;
    loop {
        let why = now.borrow_and_update().why().cloned();
        if why.as_ref() != held.as_ref().map(|(why, _)| why) {
            let before = held.take();
            let asked = match &why {
                Some(why) => Some(inhibit(conn, why).await),
                None => None,
            };
            if let Some((_, request)) = before {
                let closed = conn.call_method(Some(PORTAL), &request, Some("org.freedesktop.portal.Request"), "Close", &()).await;
                log!("log out: let go, {:?}", closed.err());
            }
            match (why, asked) {
                (Some(why), Some(Ok(request))) => {
                    log!("log out held back: {why}");
                    held = Some((why, request));
                }
                (_, Some(Err(e))) if crate::portal_request::missing(&e.to_string()) => return Err(e),
                // Asked again at the next change.
                (_, Some(Err(e))) => log!("log out not held back this time: {e}"),
                _ => {}
            }
        }
        if now.changed().await.is_err() {
            return Ok(());
        }
    }
}

/// The session held back for the reason `why`, until the request given is closed.
async fn inhibit(conn: &zbus::Connection, why: &str) -> zbus::Result<OwnedObjectPath> {
    let options = HashMap::from([("reason", Variant::from(why))]);
    let body = (crate::window_parent::portal(), LOG_OUT, options);
    let answer = conn.call_method(Some(PORTAL), DESKTOP, Some("org.freedesktop.portal.Inhibit"), "Inhibit", &body).await?.body();
    answer.deserialize()
}

#[cfg(test)]
mod tests {
    use futures_util::StreamExt;
    use zbus::connection::Builder;

    use super::*;
    use crate::audit_family_1::{Harness, own_folder, turned_middle};
    use crate::portal_request::tests::Bus;
    use crate::save_dialogs::After;

    const UNSAVED: Option<&str> = Some("Unsaved changes");
    const SAVING: Option<&str> = Some("Saving a file");

    /// Why the session would be held, after a frame.
    fn held(h: &mut Harness) -> Option<String> {
        h.frame(Vec::new());
        why()
    }

    /// A photo turned in the viewer, in English.
    fn turned(name: &str) -> Harness {
        let mut h = turned_middle(name);
        h.app.i18n = crate::i18n::I18n::new("en");
        h
    }

    /// A turned photo holds the session: no more once it is turned back, saved, dropped, or the window
    /// closes; its Save being written holds it with its own reason, to the end of the file, also with no
    /// frame drawn since.
    #[test]
    fn a_turned_photo_holds_the_session() {
        if own_folder("window_close::log_out::tests::a_turned_photo_holds_the_session") {
            return;
        }
        let mut h = turned("log-out-turned");
        assert_eq!(held(&mut h).as_deref(), UNSAVED, "turned");
        h.app.i18n = crate::i18n::I18n::new("it");
        assert_eq!(held(&mut h).as_deref(), Some("Modifiche non salvate"), "in the language chosen since");
        h.app.i18n = crate::i18n::I18n::new("en");
        h.key_with(eframe::egui::Key::Z, eframe::egui::Modifiers::COMMAND);
        assert_eq!(held(&mut h), None, "turned back");
        h.key_with(eframe::egui::Key::Y, eframe::egui::Modifiers::COMMAND);
        assert_eq!(held(&mut h).as_deref(), UNSAVED, "turned again");

        let write = crate::save_dialogs::closing_tests::save_shown(&mut h);
        assert_eq!(held(&mut h).as_deref(), SAVING, "being written");
        write.go();
        crate::test_wait::Wait::new().until("let go at the end of the file, with no frame", || why().is_none());
        h.until(|a| a.saving.is_empty(), "the save ended");
        assert_eq!(held(&mut h), None, "saved");
    }

    /// "Don't save" on leaving the photo, and on closing EyeCanSee; the window closed.
    #[test]
    fn nothing_is_held_for_changes_given_up() {
        if own_folder("window_close::log_out::tests::nothing_is_held_for_changes_given_up") {
            return;
        }
        for (n, after) in [After::Close, After::Quit].into_iter().enumerate() {
            let mut h = turned(&format!("log-out-dropped-{n}"));
            assert!(h.app.hold_for_turn(after.clone()));
            assert_eq!(held(&mut h).as_deref(), UNSAVED, "{after:?}: asked about");
            // As its button does.
            let asked = h.app.after_turn.take().unwrap();
            h.app.run_after(&h.ctx.clone(), asked);
            // The end of that frame: the next one has the close of EyeCanSee in it.
            h.app.hold_log_out();
            assert_eq!(why(), None, "{after:?}: dropped");
        }
        let mut h = turned("log-out-closed");
        assert_eq!(held(&mut h).as_deref(), UNSAVED);
        h.app.first_at_exit();
        assert_eq!(why(), None, "the window closed");
    }

    /// The editor's changes hold it, until they are undone.
    #[test]
    fn the_editor_holds_the_session() {
        if own_folder("window_close::log_out::tests::the_editor_holds_the_session") {
            return;
        }
        let mut h = crate::window_close::tests::viewer("log-out-editor");
        h.app.i18n = crate::i18n::I18n::new("en");
        h.app.open_editor(None, crate::edit_page::Tool::Select);
        h.until(|a| a.editor.as_ref().is_some_and(|w| w.read()), "the picture in the editor");
        assert_eq!(held(&mut h), None, "nothing changed");
        h.key_with(eframe::egui::Key::R, eframe::egui::Modifiers::COMMAND);
        assert_eq!(held(&mut h).as_deref(), UNSAVED, "changed");
        h.key_with(eframe::egui::Key::Z, eframe::egui::Modifiers::COMMAND);
        assert_eq!(held(&mut h), None, "undone");
    }

    /// Against a portal made up on a bus of the test's own, never the one of the desktop the tests run
    /// on: EyeCanSee says who it is, each reason is asked for and let go with the handle it was given,
    /// and after a refusal the next one is asked for all the same. A portal without it: the end.
    #[test]
    fn the_portal_is_asked_and_let_go() {
        if own_folder("window_close::log_out::tests::the_portal_is_asked_and_let_go") {
            return;
        }
        let Some(bus) = Bus::start() else { return };
        let ended = tokio::runtime::Runtime::new().unwrap().block_on(async {
            tokio::time::timeout(crate::test_wait::limit(crate::test_wait::SECS), asked_and_let_go(&bus.address)).await
        });
        ended.expect("the portal not asked, or not let go");
    }

    async fn asked_and_let_go(address: &str) {
        let portal = Builder::address(address).name(PORTAL).build().await.unwrap();
        let conn = Builder::address(address).build().await.unwrap();
        let mut calls = zbus::MessageStream::from(portal.clone());
        // The next call to the portal: its method, and the words of it that matter here.
        let mut next = async || loop {
            let m = calls.next().await.expect("the bus closed").unwrap();
            let header = m.header();
            let said = match header.member().map(|m| m.to_string()).as_deref() {
                Some("Register") => format!("Register {}", m.body().deserialize::<(String, HashMap<String, zbus::OwnedVariant>)>().unwrap().0),
                Some("Inhibit") => {
                    let (_, flags, options) = m.body().deserialize::<(String, u32, HashMap<String, zbus::OwnedVariant>)>().unwrap();
                    format!("Inhibit {flags} {}", <&str>::try_from(&*options["reason"]).unwrap())
                }
                Some("Close") => format!("Close {}", header.path().unwrap()),
                _ => continue,
            };
            return (m.clone(), said);
        };
        let handle = |n: u32| zbus::ObjectPath::try_from(format!("{DESKTOP}/request/made_up/{n}")).unwrap();
        let unsaved = |on: bool| NOW.send_modify(|now| *now = Now { unsaved: on, lang: "made up", texts: ["changes".into(), "writing".into()] });

        unsaved(true);
        let task = tokio::spawn(async move { follow(&conn, "made.up.App").await });
        let (m, said) = next().await;
        assert_eq!(said, "Register made.up.App");
        // As an older portal.
        portal.reply_error(&m.header(), "org.freedesktop.DBus.Error.UnknownMethod", &"made up").await.unwrap();
        let (m, said) = next().await;
        assert_eq!(said, "Inhibit 1 changes");
        portal.reply(&m.header(), &handle(1)).await.unwrap();

        // The changes being saved: the new reason first, then the old one goes.
        let (go, gone) = tokio::sync::oneshot::channel::<()>();
        let save = tokio::spawn(crate::save_end::under_way(async { gone.await.unwrap() }));
        unsaved(false);
        let (m, said) = next().await;
        assert_eq!(said, "Inhibit 1 writing");
        portal.reply(&m.header(), &handle(2)).await.unwrap();
        let (m, said) = next().await;
        assert_eq!(said, format!("Close {}", handle(1)));
        portal.reply(&m.header(), &()).await.unwrap();
        go.send(()).unwrap();
        save.await.unwrap();
        let (m, said) = next().await;
        assert_eq!(said, format!("Close {}", handle(2)), "saved");
        portal.reply(&m.header(), &()).await.unwrap();

        // Refused once: nothing to close, and asked again at the next change.
        unsaved(true);
        let (m, _) = next().await;
        portal.reply_error(&m.header(), "org.freedesktop.DBus.Error.NoReply", &"made up").await.unwrap();
        unsaved(false);
        unsaved(true);
        let (m, said) = next().await;
        assert_eq!(said, "Inhibit 1 changes", "asked again");
        portal.reply_error(&m.header(), "org.freedesktop.DBus.Error.UnknownMethod", &"made up").await.unwrap();
        assert!(task.await.unwrap().is_err(), "a desktop without the portal still asked");
    }
}
