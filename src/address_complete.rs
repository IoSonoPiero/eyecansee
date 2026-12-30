//! The address bar completes the name of the folder being typed (#380): the rest of the first
//! folder that matches, in grey after the cursor; Tab takes it with the separator after it. Only
//! on this computer's disks and memory sticks: phones and servers would read the network at every
//! letter. The folder typed into is read once, away from the interface, when the part before the
//! last separator changes; the letters after it choose among its folders in memory.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Key};
use eframe::egui::text::{CCursor, CCursorRange};

use crate::menu::address_id;

/// What the address bar proposes: the grey text after the cursor, and the field's text once Tab
/// takes it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Proposal {
    pub(crate) grey: String,
    pub(crate) text: String,
}

/// An address typed on this computer: not a phone or a server (`mtp://`, `sftp://` and the
/// others), not a phone, a camera or a share mounted by gvfs, not a share of the network on
/// Windows (`\\server\share`), not between quotes (Windows' Copy as path, pasted whole). And a
/// whole one, from the root (on Windows from a drive letter) or the home folder (`~/`): a path
/// without a start ("Pictures/2024") would be read from the folder the program started in.
fn on_this_computer(typed: &str, windows: bool) -> bool {
    let t = typed.trim_start();
    let whole = t.starts_with("~/")
        || (windows && t.starts_with("~\\"))
        || if windows { matches!(t.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic()) } else { t.starts_with('/') };
    whole && !(t.contains("://") || t.contains("/gvfs/") || (windows && (t.starts_with(r"\\") || t.starts_with("//"))))
}

/// The folder typed into, as typed up to its last separator (included), and the start of the
/// name typed after it. On Windows `\` and `/` both separate.
pub(crate) fn split(typed: &str, windows: bool) -> Option<(&str, &str)> {
    if !on_this_computer(typed, windows) {
        return None;
    }
    let at = if windows { typed.rfind(['/', '\\']) } else { typed.rfind('/') }?;
    Some((&typed[..=at], &typed[at + 1..]))
}

/// Where in `name` the `typed` start ends, when `name` starts with it: capitals and small letters
/// apart, as on Linux, or together (`caseless`), as on Windows. Character by character: in a
/// name without their case some letters are longer or shorter in bytes.
fn covers(name: &str, typed: &str, caseless: bool) -> Option<usize> {
    let mut chars = name.char_indices();
    for t in typed.chars() {
        let (_, c) = chars.next()?;
        let same = if caseless { c.to_lowercase().eq(t.to_lowercase()) } else { c == t };
        if !same {
            return None;
        }
    }
    Some(chars.next().map_or(name.len(), |(i, _)| i))
}

/// The proposal for `typed`, among `folders` (the folders of the one typed into, in the grid's
/// order): the first that starts with what follows the last separator; right after it, the first
/// of all (Piero, 5/12: Tab then takes it, and leaves the bar only where nothing is proposed).
/// Hidden folders only once the dot is typed. Tab writes the folder's own name, with its capitals
/// (on Windows `c:\us` becomes `c:\Users\`), then the separator typed last.
pub(crate) fn propose(typed: &str, folders: &[String], windows: bool) -> Option<Proposal> {
    let (parent, start) = split(typed, windows)?;
    let hidden = start.starts_with('.');
    let (name, at) = folders.iter().filter(|f| hidden || !f.starts_with('.')).find_map(|f| covers(f, start, windows).map(|at| (f, at)))?;
    let sep = &parent[parent.len() - 1..];
    Some(Proposal { grey: format!("{}{sep}", &name[at..]), text: format!("{parent}{name}{sep}") })
}

/// The folders in `dir`, in the grid's order (`source::natural`), links to folders among them;
/// none on a share of the network. Read away from the interface: a slow memory stick, or a folder
/// with thousands of folders in it, takes its time.
pub(crate) fn folders(dir: &Path) -> Vec<String> {
    if crate::devices::on_network(dir) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| match e.file_type() {
            Ok(t) if t.is_symlink() => std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir()),
            Ok(t) => t.is_dir(),
            Err(_) => false,
        })
        .filter(|e| !hidden_on_windows(e))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort_by(|a, b| crate::source::natural(a, b));
    names
}

/// On Windows a folder with the "hidden" attribute, which the grid leaves out as File Explorer
/// does (`source::local`): never proposed, dot or not.
#[cfg(windows)]
fn hidden_on_windows(e: &std::fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    e.metadata().is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
}

#[cfg(not(windows))]
fn hidden_on_windows(_: &std::fs::DirEntry) -> bool {
    false
}

/// What the address field's completion keeps between frames, in egui's memory while the field
/// has the keyboard (forgotten when it loses it).
#[derive(Default)]
struct State {
    /// The folder typed into, read or being read, and its folders once read.
    dir: Option<(PathBuf, Option<Vec<String>>)>,
    /// The field was changed by the user since it took the keyboard: the folder it shows is not
    /// completed.
    edited: bool,
    /// The text Esc took the proposal away from: none again until it changes.
    dismissed: Option<String>,
    /// The proposal painted in the last frame, with the text it was made for: what Tab takes.
    shown: Option<(String, Proposal)>,
    /// The text of the last frame, when its folder was still being read: no proposal yet, and Tab
    /// waits for one in the field (TL, decided 5/12: a slow memory stick or server had the second
    /// Tab leave the bar). Esc and Shift + Tab leave as always, so no time limit.
    reading: Option<String>,
}

fn state(ctx: &egui::Context) -> Arc<Mutex<State>> {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<State>>>(egui::Id::unique("address-completion")).clone())
}

/// Tests: folders whose reading waits until they are let go, as on a slow memory stick.
#[cfg(test)]
static HELD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The folder typed into, read in a thread of its own; the frame is drawn again when it is.
fn read(ctx: &egui::Context, shared: &Arc<Mutex<State>>, dir: PathBuf) {
    let (ctx, shared) = (ctx.clone(), Arc::clone(shared));
    std::thread::spawn(move || {
        #[cfg(test)]
        while HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&dir) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let found = folders(&dir);
        let mut s = shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((d, names)) = &mut s.dir
            && *d == dir
        {
            *names = Some(found);
            ctx.request_repaint();
        }
    });
}

/// Where the grey can be seen: the field (`field`) less its margins. egui clips the field's text
/// to `text`, a rectangle only as wide as the text when it is shorter than the field: the grey,
/// after the text, fell all outside it and was never seen (AC, 5/12). The right margin is as wide
/// as the left one.
fn grey_clip(field: egui::Rect, text: egui::Rect) -> egui::Rect {
    let right = (field.right() - (text.left() - field.left())).max(text.right());
    egui::Rect::from_min_max(text.min, egui::pos2(right, text.max.y))
}

/// After the address field is drawn (`out`, with `text`): the proposal in grey after the cursor,
/// when the field has the keyboard, the user changed it, the cursor is at its end without a
/// selection, and Esc did not take it away. The folder typed into is read when it changes.
pub(crate) fn paint(ui: &egui::Ui, out: &egui::text_edit::TextEditOutput, text: &str) {
    let shared = state(ui.ctx());
    let mut s = shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !out.response.response.has_focus() {
        *s = State::default();
        return;
    }
    s.edited |= out.response.response.changed();
    (s.shown, s.reading) = (None, None);
    let end = CCursor::end_of_str(text).index;
    let at_end = out.cursor_range.is_some_and(|r| r.is_empty() && r.primary.index == end);
    if !s.edited || !at_end || s.dismissed.as_deref() == Some(text) {
        return;
    }
    let Some((parent, _)) = split(text, cfg!(windows)) else { return };
    let dir = PathBuf::from(crate::navigation::typed_address(parent));
    if s.dir.as_ref().is_none_or(|(d, _)| *d != dir) {
        s.dir = Some((dir.clone(), None));
        s.reading = Some(text.to_string());
        read(ui.ctx(), &shared, dir);
        return;
    }
    let Some((_, Some(names))) = &s.dir else {
        s.reading = Some(text.to_string());
        return;
    };
    let Some(p) = propose(text, names, cfg!(windows)) else { return };
    // Where the text ends on screen: as the field paints its galley, scrolled with it.
    let origin = out.galley_pos - egui::vec2(out.galley.rect.left(), 0.0);
    let at = origin + out.galley.pos_from_cursor(CCursor::end_of_str(text)).min.to_vec2();
    let font = egui::FontSelection::Default.resolve(ui.style());
    ui.painter_at(grey_clip(out.response.response.rect, out.text_clip_rect)).text(at, egui::Align2::LEFT_TOP, &p.grey, font, ui.visuals().weak_text_color());
    s.shown = Some((text.to_string(), p));
}

/// Before the frame, with the address field on the keyboard and a proposal shown for its text:
/// Tab takes it, the cursor at the end, the keyboard staying in the field; Esc takes it away, the
/// text and the keyboard staying. Without a proposal both do what they did (Tab: the next
/// control, #311; Esc: out of the field), except Tab while the folder typed into is still being
/// read: it does nothing, the keyboard stays (`State::reading`). A Tab after a letter typed in the
/// same frame does nothing: the proposal was for the text before the letter.
pub(crate) fn keys(ctx: &egui::Context, raw: &mut egui::RawInput, address: &mut String) {
    if !ctx.memory(|m| m.has_focus(address_id())) {
        return;
    }
    let shared = state(ctx);
    let mut s = shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if s.reading.as_deref() == Some(address.as_str()) {
        raw.events.retain(|e| !matches!(e, egui::Event::Key { key: Key::Tab, modifiers, .. } if !modifiers.any()));
        return;
    }
    let Some(p) = s.shown.as_ref().filter(|(text, _)| text == address).map(|(_, p)| p.clone()) else { return };
    let (mut changed, mut tab, mut esc) = (false, false, false);
    raw.events.retain(|e| match e {
        egui::Event::Key { key: Key::Tab, pressed, modifiers, .. } if !modifiers.any() => {
            tab |= *pressed && !changed;
            false
        }
        egui::Event::Key { key: Key::Escape, pressed, modifiers, .. } if !modifiers.any() && !tab => {
            esc |= *pressed;
            false
        }
        egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Key { pressed: true, .. } => {
            changed = true;
            true
        }
        _ => true,
    });
    s.shown = None;
    if tab {
        *address = p.text;
        if let Some(mut field) = egui::TextEdit::load_state(ctx, address_id()) {
            field.cursor.set_char_range(Some(CCursorRange::one(CCursor::end_of_str(address))));
            field.store(ctx, address_id());
        }
    } else if esc {
        s.dismissed = Some(address.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    /// The text after Tab, for `typed` among `folders` on one system.
    fn after_tab(typed: &str, folders: &[&str], windows: bool) -> Option<String> {
        propose(typed, &names(folders), windows).map(|p| p.text)
    }

    /// The first folder in the grid's order: "photo2" before "photo10", capitals and small letters
    /// together; more letters narrow it.
    #[test]
    fn natural_order() {
        let mut f = names(&["photo10", "Photo3", "photo2", "pictures"]);
        f.sort_by(|a, b| crate::source::natural(a, b));
        assert_eq!(f, ["photo2", "Photo3", "photo10", "pictures"]);
        let p = propose("/home/anna/p", &f, false).unwrap();
        assert_eq!(p, Proposal { grey: "hoto2/".into(), text: "/home/anna/photo2/".into() });
        assert_eq!(propose("/home/anna/pi", &f, false).unwrap().grey, "ctures/");
        assert_eq!(propose("/home/anna/photo1", &f, false).unwrap().grey, "0/");
        assert_eq!(propose("/home/anna/px", &f, false), None);
    }

    /// Linux: capitals and small letters apart, as in a terminal. Windows: together, and Tab
    /// writes the folder's own name. The rule is a parameter: Windows' is tried here on Linux.
    #[test]
    fn capitals_on_each_system() {
        let f = ["Pictures", "pictures old"];
        assert_eq!(after_tab("/home/anna/P", &f, false).as_deref(), Some("/home/anna/Pictures/"));
        assert_eq!(after_tab("/home/anna/p", &f, false).as_deref(), Some("/home/anna/pictures old/"));
        assert_eq!(after_tab("/home/anna/PI", &f, false), None);
        assert_eq!(after_tab(r"C:\Users\anna\pI", &f, true).as_deref(), Some(r"C:\Users\anna\Pictures\"));
        assert_eq!(propose(r"C:\Users\anna\pI", &names(&f), true).unwrap().grey, r"ctures\");
        // Letters whose small one is longer or shorter in bytes: no slice in the middle of one.
        assert_eq!(after_tab("/x/İ", &["İstanbul"], false).as_deref(), Some("/x/İstanbul/"));
        assert_eq!(after_tab(r"D:\ı", &["Istanbul"], true), None);
        assert_eq!(after_tab(r"D:\ǅ", &["ǆemal"], true).as_deref(), Some(r"D:\ǆemal\"));
        assert_eq!(after_tab(r"D:\ä", &["Äpfel"], true).as_deref(), Some(r"D:\Äpfel\"));
        assert_eq!(after_tab("/x/ä", &["Äpfel"], false), None);
    }

    /// The grey is seen up to the field's right margin, as wide as its left one, also where egui
    /// clips the text to the text's own width (AC, 5/12); a text as long as the field: unchanged.
    #[test]
    fn grey_seen_to_the_field_end() {
        let r = |x0, x1| egui::Rect::from_min_max(egui::pos2(x0, 33.0), egui::pos2(x1, 48.0));
        let field = egui::Rect::from_min_max(egui::pos2(572.0, 31.0), egui::pos2(1192.0, 51.0));
        assert_eq!(grey_clip(field, r(580.0, 936.0)), r(580.0, 1184.0));
        assert_eq!(grey_clip(field, r(580.0, 1184.0)), r(580.0, 1184.0));
    }

    /// Hidden folders (a dot in front) only once the dot is typed.
    #[test]
    fn hidden_only_after_the_dot() {
        let f = [".config", ".cache", "cache", "config"];
        assert_eq!(propose("/home/anna/c", &names(&f), false).unwrap().text, "/home/anna/cache/");
        assert_eq!(propose("/home/anna/.c", &names(&f), false).unwrap().text, "/home/anna/.config/");
        assert_eq!(propose("/home/anna/.ca", &names(&f), false).unwrap().text, "/home/anna/.cache/");
        assert_eq!(after_tab("/home/anna/co", &[".config"], false), None);
    }

    /// The separator typed last goes after the name; on Linux `\` is a letter of a name. Nothing
    /// typed after the separator: the first folder, not a hidden one (Piero, 5/12). A whole name
    /// typed: only its separator in grey.
    #[test]
    fn separators() {
        let f = ["Pictures"];
        assert_eq!(after_tab("C:/Users/anna/Pi", &f, true).as_deref(), Some("C:/Users/anna/Pictures/"));
        assert_eq!(after_tab(r"C:\Users/anna\Pi", &f, true).as_deref(), Some(r"C:\Users/anna\Pictures\"));
        assert_eq!(split(r"/home/a\b", false), Some(("/home/", r"a\b")));
        assert_eq!(split(r"C:\Users\an", true), Some((r"C:\Users\", "an")));
        assert_eq!(split("C:", true), None);
        assert_eq!(split("Pictures", false), None);
        assert_eq!(after_tab("/", &f, false).as_deref(), Some("/Pictures/"));
        assert_eq!(propose("/home/anna/", &names(&f), false).unwrap(), Proposal { grey: "Pictures/".into(), text: "/home/anna/Pictures/".into() });
        assert_eq!(after_tab(r"C:\", &f, true).as_deref(), Some(r"C:\Pictures\"));
        assert_eq!(after_tab("C:/Users/", &f, true).as_deref(), Some("C:/Users/Pictures/"));
        assert_eq!(after_tab("/home/anna/", &[".cache", "photo2", "photo10"], false).as_deref(), Some("/home/anna/photo2/"), "the first in the grid's order, never a hidden one");
        assert_eq!(after_tab("/home/anna/", &[".cache"], false), None);
        assert_eq!(after_tab("/home/anna/", &[], false), None);
        assert_eq!(propose("/home/anna/Pictures", &names(&f), false).unwrap(), Proposal { grey: "/".into(), text: "/home/anna/Pictures/".into() });
        assert_eq!(after_tab("~/Pi", &f, false).as_deref(), Some("~/Pictures/"));
        assert_eq!(after_tab("/P", &f, false).as_deref(), Some("/Pictures/"));
        assert_eq!(after_tab(r"~\Pi", &f, true).as_deref(), Some(r"~\Pictures\"));
        // Without a start: read from where the program started, not proposed.
        assert_eq!(after_tab("anna/Pi", &f, false), None);
        assert_eq!(after_tab(r"anna\Pi", &f, true), None);
        assert_eq!(after_tab(r"\Users\Pi", &f, true), None);
        assert_eq!(after_tab(r"C:Users\Pi", &f, true), None);
        assert_eq!(after_tab("~anna/Pi", &f, false), None);
    }

    /// No proposal for phones, servers, gvfs mounts, shares of the network on Windows, quotes.
    #[test]
    fn none_for_phones_and_servers() {
        let f = ["DCIM", "Pictures"];
        // A made-up serial.
        for typed in ["mtp://ABCD1234EFGH/Internal storage/D", "sftp://anna@nas.lan/P", "ftp://nas.lan/P", "ftps://nas.lan:990/P", "SFTP://nas/P", "/run/user/1000/gvfs/mtp:host=Phone/Internal storage/D", "\"/home/anna/P"] {
            assert_eq!(after_tab(typed, &f, false), None, "{typed}");
            assert_eq!(after_tab(typed, &f, true), None, "{typed} on Windows");
        }
        assert_eq!(after_tab(r"\\nas\photos\P", &f, true), None);
        assert_eq!(after_tab("//nas/photos/P", &f, true), None);
        // On Linux `//` is the root.
        assert_eq!(after_tab("//home/P", &f, false).as_deref(), Some("//home/Pictures/"));
        // Spaces in front are kept, as Enter takes them away.
        assert_eq!(after_tab("  /home/P", &f, false).as_deref(), Some("  /home/Pictures/"));
    }

    /// Only folders, and links to folders; files, links to files and broken links stay out; in
    /// the grid's order.
    #[test]
    fn only_folders_are_read() {
        let dir = std::env::temp_dir().join(format!("eyecansee-complete-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["photo10", "photo2", ".hidden", "Zeta"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("photo1.jpg"), b"x").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("Zeta"), dir.join("link to zeta")).unwrap();
            std::os::unix::fs::symlink(dir.join("photo1.jpg"), dir.join("link to a file")).unwrap();
            std::os::unix::fs::symlink(dir.join("gone"), dir.join("broken")).unwrap();
        }
        let read = folders(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        let want: &[&str] = if cfg!(unix) { &[".hidden", "link to zeta", "photo2", "photo10", "Zeta"] } else { &[".hidden", "photo2", "photo10", "Zeta"] };
        assert_eq!(read, want);
        assert!(folders(&dir).is_empty());
    }

    /// #380 through the app, with the keys as the window gives them: the folder shown is not
    /// completed; typed, the first folder in the grid's order in grey once the folder is read, also
    /// right after a separator (Piero, 5/12); Tab takes it with the keyboard staying and the cursor
    /// at the end, and again the first folder inside it; without a proposal Tab leaves the field as
    /// before; Esc takes the proposal away and keeps text and keyboard, a second Esc leaves the
    /// field; Enter opens what is typed, not the proposal; a hidden folder after the dot.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn in_the_address_bar() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("address_complete::tests::in_the_address_bar") {
            return;
        }
        let dir = folder("complete", &["alpine.png"]);
        for d in ["alpha10", "alpha2/sub", ".alps", "Beta"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let base = format!("{}/", dir.display());
        let mut h = Harness::new(&dir);
        h.keep_painted = true;
        // Wide enough for the long folder of the test run: past the field's end the grey is cut.
        h.size = egui::vec2(2560.0, 900.0);
        let focused = |h: &Harness| h.ctx.memory(|m| m.has_focus(address_id()));
        let painted = |h: &Harness, grey: &str| h.visible(grey);
        let until_grey = |h: &mut Harness, grey: &str| {
            let wait = crate::test_wait::Wait::new();
            while !painted(h, grey) {
                wait.check(|| format!("{grey:?} shown: {:?}", h.app.address));
                h.frame(Vec::new());
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        let type_over = |h: &mut Harness, typed: &str| {
            h.ctx.memory_mut(|m| m.request_focus(address_id()));
            h.app.address.clear();
            h.frame(Vec::new());
            h.frame(vec![egui::Event::Text(typed.to_string())]);
        };
        // The field with the keyboard and the open folder in it: nothing proposed.
        h.ctx.memory_mut(|m| m.request_focus(address_id()));
        for _ in 0..5 {
            h.frame(Vec::new());
        }
        assert!(focused(&h) && h.app.address.starts_with(&base[..base.len() - 1]), "{:?}", h.app.address);
        assert!(state(&h.ctx).lock().unwrap().shown.is_none(), "nothing proposed for the folder shown");
        // Right after the separator: the first folder, not the hidden one.
        type_over(&mut h, &base);
        until_grey(&mut h, "alpha2/");
        type_over(&mut h, &format!("{base}al"));
        until_grey(&mut h, "pha2/");
        h.key(Key::Tab);
        assert_eq!(h.app.address, format!("{base}alpha2/"));
        assert!(focused(&h), "Tab took the proposal: the keyboard stays");
        // At once the first folder inside it: Tab takes that too, and stays in the field.
        until_grey(&mut h, "sub/");
        h.key(Key::Tab);
        assert_eq!(h.app.address, format!("{base}alpha2/sub/"));
        assert!(focused(&h), "Tab took the folder inside: the keyboard stays");
        h.frame(vec![egui::Event::Text("x".into())]);
        assert_eq!(h.app.address, format!("{base}alpha2/sub/x"), "a letter after Tab goes at the end");
        // Nothing to propose in an empty folder: Tab leaves the field as before (#311).
        h.key(Key::Backspace);
        let ctx = h.ctx.clone();
        h.until(|_| state(&ctx).lock().unwrap().dir.as_ref().is_some_and(|(d, names)| d.ends_with("alpha2/sub") && names.is_some()), "the empty folder read");
        h.frame(Vec::new());
        h.key(Key::Tab);
        assert_eq!(h.app.address, format!("{base}alpha2/sub/"));
        assert!(!focused(&h), "without a proposal Tab moves on");
        // Esc: the proposal goes, the text and the keyboard stay; then Tab moves on.
        type_over(&mut h, &format!("{base}B"));
        until_grey(&mut h, "eta/");
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(focused(&h) && h.app.address == format!("{base}B"), "{:?}", h.app.address);
        assert!(!painted(&h, "eta/"));
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(!focused(&h) && h.app.address == format!("{base}B"), "the second Esc leaves the field: {:?}", h.app.address);
        // Hidden folders after the dot.
        type_over(&mut h, &format!("{base}.a"));
        until_grey(&mut h, "lps/");
        // Enter opens what is typed: no folder "alph", the grid stays where it was; a whole name
        // with only its separator in grey opens that folder.
        type_over(&mut h, &format!("{base}alph"));
        until_grey(&mut h, "a2/");
        h.key(crate::audit_family_1::enter());
        h.frame(Vec::new());
        assert!(!h.app.dir.contains("alpha"), "{:?}", h.app.dir);
        type_over(&mut h, &format!("{base}Beta"));
        let wait = crate::test_wait::Wait::new();
        // "/" alone is painted in the tree too: the proposal itself.
        while !state(&h.ctx).lock().unwrap().shown.as_ref().is_some_and(|(_, p)| p.grey == "/") {
            wait.check(|| "the separator proposed".into());
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.key(crate::audit_family_1::enter());
        h.until(|app| app.dir.ends_with("complete/Beta/"), "Beta opened by Enter");
    }

    /// #380 as a person types (AC, 5/12): the program started on a folder, its address in the
    /// field; a click in the field, Ctrl + A, then one letter per frame with the keys the window
    /// gives (key down, text, key up). The rest of the first folder in grey, seen: inside the
    /// rectangle it is clipped to, not only drawn.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn typed_letter_by_letter() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("address_complete::tests::typed_letter_by_letter") {
            return;
        }
        let dir = folder("complete-typed", &["foto1.jpg"]);
        for d in ["foto2", "foto10", "Foto3", ".nascosta", "Zeta"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let mut h = Harness::new(&dir);
        h.keep_painted = true;
        // Wide enough for the long folder of the test run: past the field's end the grey is cut.
        h.size = egui::vec2(2560.0, 900.0);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        // A click in the field.
        let rect = h.ctx.read_response(address_id()).expect("the address field drawn").rect;
        let at = rect.center();
        h.frame(vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
        ]);
        h.frame(vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }]);
        h.frame(Vec::new());
        assert!(h.ctx.memory(|m| m.has_focus(address_id())), "the click gave the field the keyboard");
        h.key_with(Key::A, egui::Modifiers::COMMAND);
        let typed = format!("{}/f", dir.display());
        for c in typed.chars() {
            let key = Key::from_name(&c.to_ascii_uppercase().to_string());
            let mut events = Vec::new();
            if let Some(key) = key {
                events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
            }
            events.push(egui::Event::Text(c.to_string()));
            h.frame(events);
            if let Some(key) = key {
                h.frame(vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }]);
            }
        }
        assert_eq!(h.app.address, typed);
        let wait = crate::test_wait::Wait::new();
        while !h.visible("oto2/") {
            wait.check(|| format!("a grey for {:?}: {:?}", h.app.address, state(&h.ctx).lock().unwrap().shown));
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// TL (#380, decided 5/12): a folder slow to read (a memory stick, a server) is still being
    /// read when the second Tab comes; Tab waits in the field for its proposal instead of leaving
    /// the bar, then takes it. Shift + Tab leaves as always, also while the folder is read.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn tab_waits_for_a_slow_folder() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("address_complete::tests::tab_waits_for_a_slow_folder") {
            return;
        }
        let dir = folder("complete-slow", &["a.png"]);
        std::fs::create_dir_all(dir.join("slow/inside/deeper")).unwrap();
        let (slow, inside) = (dir.join("slow"), dir.join("slow/inside"));
        let hold = |d: &PathBuf, on: bool| {
            let mut held = HELD.lock().unwrap();
            held.retain(|h| h != d);
            if on {
                held.push(d.clone());
            }
        };
        hold(&slow, true);
        hold(&inside, true);
        let base = format!("{}/", dir.display());
        let mut h = Harness::new(&dir);
        h.keep_painted = true;
        h.size = egui::vec2(2560.0, 900.0);
        let focused = |h: &Harness| h.ctx.memory(|m| m.has_focus(address_id()));
        let until_grey = |h: &mut Harness, grey: &str| {
            let wait = crate::test_wait::Wait::new();
            while !h.visible(grey) {
                wait.check(|| format!("{grey:?} shown: {:?}", h.app.address));
                h.frame(Vec::new());
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        // Asked for, and not read yet: held.
        let until_asked = |h: &mut Harness, d: &PathBuf| {
            let wait = crate::test_wait::Wait::new();
            while !matches!(&state(&h.ctx).lock().unwrap().dir, Some((asked, None)) if asked == d) {
                wait.check(|| format!("{d:?} being read"));
                h.frame(Vec::new());
            }
            h.frame(Vec::new());
        };
        h.ctx.memory_mut(|m| m.request_focus(address_id()));
        h.app.address.clear();
        h.frame(Vec::new());
        h.frame(vec![egui::Event::Text(format!("{base}sl"))]);
        until_grey(&mut h, "ow/");
        h.key(Key::Tab);
        assert_eq!(h.app.address, format!("{base}slow/"));
        // "slow" still being read: the second Tab stays in the field and changes nothing.
        until_asked(&mut h, &slow);
        h.key(Key::Tab);
        h.frame(Vec::new());
        assert!(focused(&h), "Tab while the folder is read left the field");
        assert_eq!(h.app.address, format!("{base}slow/"));
        // Read: its first folder in grey, and Tab takes it.
        hold(&slow, false);
        until_grey(&mut h, "inside/");
        h.key(Key::Tab);
        assert_eq!(h.app.address, format!("{base}slow/inside/"));
        assert!(focused(&h), "Tab took the folder inside: the keyboard stays");
        // "inside" still being read: Shift + Tab leaves all the same.
        until_asked(&mut h, &inside);
        h.key_with(Key::Tab, egui::Modifiers::SHIFT);
        // The keyboard goes back to the control before in the next frame.
        h.frame(Vec::new());
        let left = !focused(&h);
        hold(&inside, false);
        assert!(left, "Shift + Tab stayed in the field while the folder was read");
    }

    /// #380: the Keys button lists Enter, Tab and Esc of the address bar only while its field has
    /// the keyboard, as the keys of a window only while it is open (rule of 29/11). Enter, which
    /// opens the address (`toolbar_end`), first (TK8, Keys check of 18/12, point 5).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn keys_only_while_typing() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("address_complete::tests::keys_only_while_typing") {
            return;
        }
        let mut h = Harness::new(&folder("complete-keys", &["a.png"]));
        h.keep_painted = true;
        let text = h.app.i18n.t("hint-address");
        let keys: Vec<&str> = text.split('|').filter_map(|p| p.split_once(':')).map(|(key, _)| key.trim()).collect();
        assert!(matches!(keys[..], ["Enter" | "Invio", "Tab", "Esc"]), "{text}");
        let rows: Vec<String> = text.split('|').filter_map(|p| p.split_once(':')).map(|(_, what)| what.trim().to_string()).collect();
        let listed = |h: &Harness| rows.iter().all(|what| h.painted.iter().any(|(t, _)| t == what));
        h.app.keys_open = true;
        h.frame(Vec::new());
        assert!(!listed(&h), "the field without the keyboard: not listed");
        h.ctx.memory_mut(|m| m.request_focus(address_id()));
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(listed(&h), "the field with the keyboard: listed");
        h.blur();
        h.frame(Vec::new());
        assert!(!listed(&h), "out of the field: gone");
    }
}
