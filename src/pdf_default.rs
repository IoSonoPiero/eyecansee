//! EyeCanSee as the app that opens PDF documents, on Linux (#396): the box of the first-start
//! window and of Options > PDF, off until the user ticks it. EyeCanSee never becomes the
//! default by itself: `application/pdf` is not in its desktop file, which would be enough where
//! nobody chose a reader, and the choice is written only with the PDF engine here (`App`, below).
//!
//! The choice is one line of the user's `mimeapps.list` (the freedesktop.org specification
//! "Association between MIME types and applications"), read by GNOME (GIO), KDE and `xdg-mime`:
//!
//! ```text
//! [Default Applications]
//! application/pdf=eyecansee.desktop;org.gnome.Papers.desktop
//! ```
//!
//! The value is a list, of which the first program there opens the type. EyeCanSee puts its own
//! name in front and leaves what was there: the program of before is remembered by the line
//! itself, unticking the box takes away that name and nothing else, and once EyeCanSee is
//! uninstalled the system goes on with the program of before. Only that line is touched, here and
//! not by `gio mime` or `xdg-mime`: the first starts the file afresh when it cannot read it,
//! neither keeps the program of before, and in the Flatpak both would write inside the sandbox.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

const TYPE: &str = "application/pdf";
const LIST: &str = "mimeapps.list";
const DEFAULT: &str = "[Default Applications]";
const ADDED: &str = "[Added Associations]";

/// Where this session keeps its lists and its desktop files.
#[derive(Debug)]
struct Places {
    /// The user's settings: its lists are the ones written.
    config: PathBuf,
    /// The user's desktop files, where older programs wrote their list: read after, and cleared of
    /// our name too.
    data: PathBuf,
    /// The folders whose lists come after, in their order.
    after: Vec<PathBuf>,
    /// The folders of the desktop files, in their order. None in the Flatpak, which does not see
    /// them all: there every program of a list is taken as installed.
    apps: Vec<PathBuf>,
    /// The desktops of the session (`XDG_CURRENT_DESKTOP`), in lower case: each may have lists of
    /// its own, `gnome-mimeapps.list`, which come before the others of the same folder.
    desktops: Vec<String>,
    /// Where the programs are (`PATH`).
    path: Vec<PathBuf>,
}

/// This copy, when the applications menu has a desktop file that starts it.
#[derive(Debug)]
pub(crate) struct Here {
    /// The name of that desktop file.
    id: String,
    places: Places,
}

/// How this copy runs, to know the desktop file that starts it.
struct Running {
    exe: PathBuf,
    appimage: Option<PathBuf>,
}

/// What a desktop file says, of its group `[Desktop Entry]`.
#[derive(Default, Debug)]
struct Entry {
    exec: String,
    try_exec: String,
    hidden: bool,
    no_display: bool,
}

impl Entry {
    fn read(text: &str) -> Self {
        let mut e = Entry::default();
        let mut inside = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                inside = line == "[Desktop Entry]";
            } else if let Some((key, value)) = line.split_once('=').filter(|_| inside) {
                match (key.trim_end(), value.trim_start()) {
                    ("Exec", v) => e.exec = v.to_string(),
                    ("TryExec", v) => e.try_exec = v.to_string(),
                    ("Hidden", v) => e.hidden = v == "true",
                    ("NoDisplay", v) => e.no_display = v == "true",
                    _ => {}
                }
            }
        }
        e
    }

    /// The program it starts, and whether it is given the file to open. `env NAME=value` in
    /// front is passed over.
    fn command(&self) -> (Option<String>, bool) {
        let mut words = words(&self.exec).into_iter().peekable();
        if words.next_if(|w| w == "env" || w.ends_with("/env")).is_some() {
            while words.next_if(|w| w.contains('=')).is_some() {}
        }
        let program = words.next();
        (program, words.any(|w| matches!(w.as_str(), "%f" | "%F" | "%u" | "%U")))
    }
}

/// The words of an `Exec` line: divided by spaces, but inside double quotes.
fn words(exec: &str) -> Vec<String> {
    let (mut all, mut word, mut quoted) = (Vec::new(), None::<String>, false);
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            '\\' => word.get_or_insert_default().extend(chars.next()),
            c if c.is_whitespace() && !quoted => all.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    all.extend(word);
    all
}

impl Places {
    /// From the environment (`var`); `None` without a home. In the Flatpak the `XDG_…_HOME` are
    /// the sandbox's: the user's come as `HOST_XDG_…_HOME`, when they are not the usual ones.
    fn of(var: impl Fn(&str) -> Option<OsString>, flatpak: bool) -> Option<Self> {
        // As the specification says: empty or not absolute, as if it were not there.
        let folder = |v: &str| var(v).map(PathBuf::from).filter(|p| p.is_absolute());
        let folders = |v: &str, or: &str| -> Vec<PathBuf> {
            let set = var(v).filter(|s| !s.is_empty()).unwrap_or_else(|| or.into());
            std::env::split_paths(&set).filter(|p| p.is_absolute()).collect()
        };
        let home = folder("HOME")?;
        let of_user = |v: &str, or: &str| folder(&if flatpak { format!("HOST_{v}") } else { v.to_string() }).unwrap_or_else(|| home.join(or));
        let (config, data) = (of_user("XDG_CONFIG_HOME", ".config"), of_user("XDG_DATA_HOME", ".local/share"));
        let mut apps = vec![data.join("applications")];
        let mut after = Vec::new();
        if !flatpak {
            apps.extend(folders("XDG_DATA_DIRS", "/usr/local/share:/usr/share").iter().map(|d| d.join("applications")));
            after.extend(folders("XDG_CONFIG_DIRS", "/etc/xdg"));
        }
        after.extend(apps.iter().cloned());
        if flatpak {
            apps.clear();
        }
        let desktops = var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_string_lossy().split(':').filter(|d| !d.is_empty()).map(str::to_lowercase).collect();
        Some(Places { config, data: data.join("applications"), after, apps, desktops, path: folders("PATH", "/usr/bin") })
    }

    /// The lists of a folder, in their order.
    fn lists_in(&self, dir: &Path) -> Vec<PathBuf> {
        self.desktops.iter().map(|d| dir.join(format!("{d}-{LIST}"))).chain([dir.join(LIST)]).collect()
    }

    /// The desktop file `id`: the first with that name, whose `-` may stand for folders.
    fn entry(&self, id: &str) -> Option<Entry> {
        #[cfg(test)]
        tests::LOOKS.with(|n| n.set(n.get() + 1));
        let in_folders = id.match_indices('-').map(|(i, _)| format!("{}/{}", id[..i].replace('-', "/"), &id[i + 1..]));
        let names: Vec<String> = std::iter::once(id.to_string()).chain(in_folders).collect();
        let text = self.apps.iter().flat_map(|dir| names.iter().map(move |n| dir.join(n))).find_map(|p| std::fs::read_to_string(p).ok())?;
        Some(Entry::read(&text))
    }

    /// The file of a program named as in a desktop file.
    fn program(&self, name: &str) -> Option<PathBuf> {
        let found = if name.contains('/') { Some(PathBuf::from(name)) } else { self.path.iter().map(|d| d.join(name)).find(|p| p.is_file()) };
        found?.canonicalize().ok()
    }

    /// Whether the program of a list can be used, as the desktops see it: its desktop file is
    /// there, not hidden, and so is what it starts. Otherwise they pass to the next.
    fn works(&self, id: &str) -> bool {
        self.apps.is_empty()
            || self.entry(id).is_some_and(|e| {
                let there = |name: &str| name.is_empty() || self.program(name).is_some();
                !e.hidden && there(&e.try_exec) && there(&e.command().0.unwrap_or_default())
            })
    }

    /// The first program of a value that works.
    fn first(&self, value: &str) -> Option<String> {
        value.split(';').map(str::trim).find(|id| !id.is_empty() && self.works(id)).map(str::to_string)
    }

    /// The program the lists say opens PDF documents, and the list that says it. `None`: they say
    /// nothing, the system chooses among those that declare the type, which EyeCanSee does not.
    fn chosen(&self) -> Option<(PathBuf, String)> {
        // KDE takes an association added by the user as a choice too.
        let kde = self.desktops.iter().any(|d| d == "kde");
        std::iter::once(&self.config).chain(&self.after).flat_map(|dir| self.lists_in(dir)).find_map(|list| {
            let text = std::fs::read_to_string(&list).ok()?;
            // Written twice in a list, the last one counts.
            let said = |group| values(&text, group).last().and_then(|v| self.first(v));
            let added = || if kde && list.ends_with(LIST) { said(ADDED) } else { None };
            said(DEFAULT).or_else(added).map(|id| (list.clone(), id))
        })
    }

    /// The desktop file that starts this copy with a file, if the menu has one: of an AppImage any
    /// that starts that AppImage, otherwise the one of the package (`test_copy::NAME`).
    fn starts(&self, running: &Running) -> Option<String> {
        let own = format!("{}.desktop", crate::test_copy::NAME);
        if running.appimage.is_none() {
            return Some(own).filter(|id| self.starts_with(running, id));
        }
        let mut ids: Vec<String> = self.apps.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().filter_map(|f| f.file_name().into_string().ok()).filter(|n| n.ends_with(".desktop")).collect();
        ids.sort();
        ids.into_iter().find(|id| self.starts_with(running, id))
    }

    /// Whether the desktop file `id` starts this copy with a file, in the menu.
    fn starts_with(&self, running: &Running, id: &str) -> bool {
        let Some(e) = self.entry(id) else { return false };
        let (Some(program), true) = e.command() else { return false };
        let Some(program) = self.program(&program) else { return false };
        let mine = match &running.appimage {
            Some(file) => program == *file,
            // The red copy is started by the script next to it.
            None => program == running.exe || cfg!(feature = "test-copy") && program.file_name().is_some_and(|n| n == "avvia.sh") && program.parent() == running.exe.parent(),
        };
        mine && !e.hidden && !e.no_display
    }

    /// The folders of the menu, each with when it last changed.
    fn folders_now(&self) -> Vec<(PathBuf, Option<std::time::SystemTime>)> {
        self.apps.iter().map(|d| (d.clone(), std::fs::metadata(d).and_then(|m| m.modified()).ok())).collect()
    }

    /// `starts`, but for an AppImage the desktop files of the menu are not read again while its
    /// folders stay as they were (audit 15/12 P.2): `Options > PDF` asks every 2 seconds.
    /// The one found is looked at again alone, as for the other copies; none found stays none.
    fn starts_kept(&self, running: &Running, found: &mut Option<Found>) -> Option<String> {
        let Some(appimage) = &running.appimage else { return self.starts(running) };
        // Before the files: a change while they are read is seen at the next look.
        let folders = self.folders_now();
        if let Some(f) = found.as_ref().filter(|f| f.appimage == *appimage && f.folders == folders) {
            match &f.id {
                None => return None,
                Some(id) if self.starts_with(running, id) => return Some(id.clone()),
                Some(_) => {}
            }
        }
        let id = self.starts(running);
        *found = Some(Found { appimage: appimage.clone(), folders, id: id.clone() });
        id
    }
}

/// What `Places::starts` found for an AppImage, with the folders of the menu as they were then.
#[derive(Debug)]
struct Found {
    appimage: PathBuf,
    folders: Vec<(PathBuf, Option<std::time::SystemTime>)>,
    id: Option<String>,
}

/// `Found` for `here`, until `forget`.
static FOUND: std::sync::Mutex<Option<Found>> = std::sync::Mutex::new(None);

/// The lines of a list, each with whether it is the one of PDF documents in `group` and, there,
/// where its value starts.
fn lines<'a>(text: &'a str, group: &'a str) -> impl Iterator<Item = (&'a str, Option<usize>)> {
    let mut inside = false;
    text.split_inclusive('\n').map(move |line| {
        if line.starts_with('[') {
            inside = line.trim_end() == group;
        }
        (line, line.find('=').filter(|at| inside && line[..*at].trim() == TYPE).map(|at| at + 1))
    })
}

/// The values of PDF documents in `group`.
fn values<'a>(text: &'a str, group: &'a str) -> impl Iterator<Item = &'a str> {
    lines(text, group).filter_map(|(line, at)| Some(line[at?..].trim()))
}

/// `text` with the values of PDF documents in `group` changed by `f`, the line taken away where it
/// gives `None`; every other line as it was.
fn changed(text: &str, group: &str, f: impl Fn(&str) -> Option<String>) -> String {
    lines(text, group)
        .map(|(line, at)| {
            let Some(at) = at else { return line.to_string() };
            let end = line.trim_end_matches(['\r', '\n']).len();
            f(&line[at..end]).map_or_else(String::new, |v| format!("{}{v}{}", &line[..at], &line[end..]))
        })
        .collect()
}

/// `text` with `id` in front of what opens PDF documents.
fn with(text: &str, id: &str) -> String {
    if values(text, DEFAULT).next().is_some() {
        return changed(text, DEFAULT, |v| Some(if v.trim().is_empty() { id.to_string() } else { format!("{id};{v}") }));
    }
    let line = format!("{TYPE}={id}\n");
    let ended = |t: &str| if t.is_empty() || t.ends_with('\n') { t.to_string() } else { format!("{t}\n") };
    // At the end of the group, before the empty lines that divide it from the next.
    let (mut inside, mut at, mut end) = (false, 0, None);
    for l in text.split_inclusive('\n') {
        at += l.len();
        if l.starts_with('[') {
            inside = end.is_none() && l.trim_end() == DEFAULT;
        }
        if inside && !l.trim().is_empty() {
            end = Some(at);
        }
    }
    match end {
        Some(end) => format!("{}{line}{}", ended(&text[..end]), &text[end..]),
        None if text.trim().is_empty() => format!("{text}{DEFAULT}\n{line}"),
        None => format!("{}\n{DEFAULT}\n{line}", ended(text)),
    }
}

/// `text` without `id` where it is the one that counts in `group`; where another program comes
/// first, chosen since, the line stays as it is.
fn without(text: &str, group: &str, id: &str, works: impl Fn(&str) -> bool) -> String {
    changed(text, group, |v| {
        let mut all: Vec<&str> = v.split(';').collect();
        let counts = all.iter().position(|p| !p.trim().is_empty() && (p.trim() == id || works(p.trim())));
        let Some(i) = counts.filter(|i| all[*i].trim() == id) else { return Some(v.to_string()) };
        all.remove(i);
        all.iter().any(|p| !p.trim().is_empty()).then(|| all.join(";"))
    })
}

/// A list as it was before: `None` when it was not there.
type Before = (PathBuf, Option<String>);

/// The list at `path` changed by `f`, written whole next to it and then put in its place: true when
/// it changed. A link is followed, the file it leads to changed. A list that cannot be read, or
/// that may not be written, stays as it is.
fn rewrite(path: &Path, before: &mut Vec<Before>, f: impl Fn(&str) -> String) -> std::io::Result<bool> {
    let link = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink());
    let target = if link { path.canonicalize()? } else { path.to_path_buf() };
    let old = match std::fs::read(&target) {
        Ok(bytes) => Some(String::from_utf8(bytes).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let new = f(old.as_deref().unwrap_or_default());
    if new == old.as_deref().unwrap_or_default() {
        return Ok(false);
    }
    if std::fs::metadata(&target).is_ok_and(|m| m.permissions().readonly()) {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    before.push((target.clone(), old));
    put(&target, &new)?;
    log!("pdf default: {} written", target.display());
    Ok(true)
}

/// `text` in the list at `path`, with the rights it had.
fn put(path: &Path, text: &str) -> std::io::Result<()> {
    let rights = std::fs::metadata(path).ok().map(|m| m.permissions());
    crate::servers::write_safely(path, text.as_bytes(), |_| true)?;
    rights.map_or(Ok(()), |r| std::fs::set_permissions(path, r))
}

impl Here {
    /// Whether PDF documents open with this copy, as the system has it now.
    pub(crate) fn is_default(&self) -> bool {
        self.places.chosen().is_some_and(|(_, id)| id == self.id)
    }

    /// Makes this copy the one that opens PDF documents, or gives them back to the program of
    /// before. When it does not come out, the lists go back as they were. The error is the
    /// system's, for the log and the message.
    pub(crate) fn set(&self, on: bool) -> Result<(), String> {
        if self.is_default() == on {
            return Ok(());
        }
        let mut before = Vec::new();
        let done = if on { self.turn_on(&mut before) } else { self.turn_off(&mut before) };
        let done = done.map_err(|e| e.to_string()).and_then(|()| {
            let now = self.places.chosen();
            if now.as_ref().is_some_and(|(_, id)| *id == self.id) == on { Ok(()) } else { Err(format!("still {now:?}")) }
        });
        if done.is_err() {
            for (path, old) in before.iter().rev() {
                let back = match old {
                    Some(text) => put(path, text),
                    None => std::fs::remove_file(path),
                };
                log!("pdf default: {} as before: {back:?}", path.display());
            }
        }
        done
    }

    /// In the user's list, and in the one of the desktop (`gnome-mimeapps.list`) where that has a
    /// choice for the PDFs, which would come first.
    fn turn_on(&self, before: &mut Vec<Before>) -> std::io::Result<()> {
        for list in self.places.lists_in(&self.places.config) {
            let decides = std::fs::read_to_string(&list).is_ok_and(|t| values(&t, DEFAULT).next().is_some());
            if decides || list.ends_with(LIST) {
                rewrite(&list, before, |t| with(t, &self.id))?;
            }
        }
        Ok(())
    }

    /// Out of every list of the user's where it comes first, those of other desktops too; from the
    /// associations added only if EyeCanSee would still open the PDFs by them (KDE).
    fn turn_off(&self, before: &mut Vec<Before>) -> std::io::Result<()> {
        let folders = [&self.places.config, &self.places.data].into_iter().filter_map(|d| std::fs::read_dir(d).ok());
        let mut lists: Vec<PathBuf> = folders.flatten().flatten().map(|f| f.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(LIST))).collect();
        lists.sort();
        for group in [DEFAULT, ADDED] {
            while self.is_default() {
                let mut any = false;
                for list in &lists {
                    any |= rewrite(list, before, |t| without(t, group, &self.id, |id| self.places.works(id)))?;
                }
                if !any {
                    break;
                }
            }
        }
        Ok(())
    }
}

/// Whether the Flatpak may write the user's files (`/.flatpak-info`): taken away by the user
/// (Flatseal), there is nothing to offer.
fn writes_home(info: &str) -> bool {
    info.lines().find_map(|l| l.strip_prefix("filesystems=")).is_some_and(|all| all.split(';').any(|f| matches!(f.trim(), "host" | "home")))
}

/// This copy, where the choice can be made: on Linux, in a build with the PDFs, started by a
/// desktop file of the menu (the RPM, `install-linux.sh`, the red copy, an AppImage put in the
/// menu), or in the Flatpak. `None` in a build started from its folder, and on Windows, where only
/// the user can choose (`default_app.rs`).
pub(crate) fn here() -> Option<Here> {
    if cfg!(windows) || engine().is_none() {
        return None;
    }
    // The tests: only in folders made for them, never in the user's.
    #[cfg(test)]
    if !tests::own_folders() {
        return None;
    }
    let var = |v: &str| std::env::var_os(v);
    if let Some(id) = var("FLATPAK_ID") {
        let allowed = std::fs::read_to_string("/.flatpak-info").is_ok_and(|info| writes_home(&info));
        return Some(Here { id: format!("{}.desktop", id.to_string_lossy()), places: Places::of(var, true).filter(|_| allowed)? });
    }
    let places = Places::of(var, false)?;
    let exe = crate::new_window::this_program().ok()?;
    let appimage = crate::update::appimage().and_then(|p| p.canonicalize().ok());
    let id = places.starts_kept(&Running { exe, appimage }, &mut FOUND.lock().unwrap_or_else(std::sync::PoisonError::into_inner))?;
    Some(Here { id, places })
}

/// The PDF engine among the add-ons: none in a build without the PDFs.
fn engine() -> Option<crate::component::Component> {
    crate::component::addons().into_iter().map(|a| a.component).find(|c| Some(c.kind) == crate::first_start::Page::PdfDefault.addon())
}

/// The PDF engine is on the disk, looked for now.
fn engine_here() -> bool {
    engine().and_then(|c| crate::component::path(&c)).is_some_and(|p| p.is_file())
}

/// Whether the first-start window has its page: where the choice can be made and is not made yet.
pub(crate) fn ask_at_start() -> bool {
    here().is_some_and(|h| !h.is_default())
}

/// The last look for `shown`: when, and what it found.
static LOOKED: std::sync::Mutex<Option<(std::time::Instant, Option<bool>)>> = std::sync::Mutex::new(None);

/// Looks at the system again at the next `shown`.
pub(crate) fn forget() {
    *LOOKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    *FOUND.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

/// The box of Options > PDF: ticked or not as the system has it now, `None` without a box.
/// There is one with the PDF engine here, or to give the PDFs back without it. Asked at every
/// frame: the lists are read at most every 2 seconds.
#[cfg(any(test, feature = "pdf"))]
pub(crate) fn shown() -> Option<bool> {
    let mut looked = LOOKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match *looked {
        Some((at, found)) if at.elapsed() < std::time::Duration::from_secs(2) => found,
        _ => {
            let found = here().map(|h| h.is_default()).filter(|on| *on || engine_here());
            *looked = Some((std::time::Instant::now(), found));
            found
        }
    }
}

impl crate::App {
    /// The box of Options, or the choice of the first-start window once it counts: written at
    /// once, a failure in a message.
    pub(crate) fn pdf_default_set(&mut self, on: bool) {
        self.first_start_after.pdfs = false;
        let done = here().map_or_else(|| Err("no desktop file starts this copy".to_string()), |h| h.set(on));
        forget();
        log!("pdf default: {on}: {done:?}");
        if let Err(e) = done {
            let why = self.i18n.told_known(&e).map_or_else(String::new, |why| format!("\n\n{why}"));
            let text = format!("{}{why}", self.i18n.t("default-app-pdf-failed"));
            let notice = crate::save_dialogs::Notice::new(self.i18n.t("default-app-title"), text);
            self.notice = Some(crate::save_dialogs::Notice { warning: true, help: Some("help:options"), ..notice });
        }
    }

    /// The first-start window closed with its box ticked and Done: the choice is made only with
    /// the engine here; with its download under way it waits for it, in memory only, so that
    /// closing EyeCanSee halfway leaves it undone.
    pub(crate) fn pdf_default_chosen(&mut self) {
        self.first_start_after.pdfs = true;
        self.pdf_default_waiting();
    }

    /// At every frame: the choice waiting for the engine, made once it has arrived, dropped when
    /// its download failed.
    pub(crate) fn pdf_default_waiting(&mut self) {
        use crate::first_start::{Download, PdfChoice, pdf_choice};
        if !self.first_start_after.pdfs {
            return;
        }
        let Some(c) = engine() else { return };
        let slot = self.downloads.get(c.kind);
        let running = slot.is_some() && crate::addons_ui::download(slot) == Download::Running;
        match pdf_choice(engine_here(), running) {
            PdfChoice::Now => self.pdf_default_set(true),
            PdfChoice::Wait => {}
            PdfChoice::Drop => {
                log!("pdf default: the engine did not arrive, nothing changed");
                self.first_start_after.pdfs = false;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
