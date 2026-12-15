use super::*;

/// The environment's folders are those of a test made for them (`own_folder`), none the user's.
pub(super) fn own_folders() -> bool {
    let Some(run) = std::env::var_os("AUDIT_ENV") else { return false };
    ["XDG_CONFIG_HOME", "XDG_DATA_HOME"].iter().all(|v| std::env::var_os(v).is_some_and(|d| Path::new(&d).starts_with(&run)))
}

/// In a test with folders of its own (`own_folder`): the menu has an entry that starts this test
/// program, as the package's, so that `here` finds it. The list the choice is written in.
#[cfg(all(not(windows), feature = "pdf"))]
pub(crate) fn in_the_menu() -> PathBuf {
    assert!(own_folders(), "the user's folders");
    let folder = |v: &str| PathBuf::from(std::env::var_os(v).unwrap());
    let apps = folder("XDG_DATA_HOME").join("applications");
    std::fs::create_dir_all(&apps).unwrap();
    let exe = std::env::current_exe().unwrap();
    std::fs::write(apps.join(format!("{}.desktop", crate::test_copy::NAME)), format!("[Desktop Entry]\nType=Application\nName=x\nExec=\"{}\" %f\n", exe.display())).unwrap();
    folder("XDG_CONFIG_HOME").join(LIST)
}

thread_local! {
    /// The desktop files looked for (`Places::entry`) by this test.
    pub(super) static LOOKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const US: &str = "eyecansee.desktop";

/// A computer made up in a temporary folder: the user's settings and data, the system's, programs.
struct World {
    root: PathBuf,
    here: Here,
}

impl World {
    /// With EyeCanSee, "papers.desktop" and "other.desktop" in the menu, and GNOME's own list,
    /// which opens the PDFs with Papers.
    fn new(name: &str, desktops: &str) -> Self {
        let root = std::env::temp_dir().join(format!("eyecansee-pdf-default-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["config", "data/applications", "sys/applications", "bin"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let root = root.canonicalize().unwrap();
        let vars = |v: &str| -> Option<OsString> {
            Some(match v {
                "HOME" => root.clone().into(),
                "XDG_CONFIG_HOME" => root.join("config").into(),
                "XDG_DATA_HOME" => root.join("data").into(),
                "XDG_DATA_DIRS" => root.join("sys").into(),
                "XDG_CONFIG_DIRS" => root.join("etc").into(),
                "XDG_CURRENT_DESKTOP" => desktops.into(),
                "PATH" => root.join("bin").into(),
                _ => return None,
            })
        };
        let here = Here { id: US.into(), places: Places::of(vars, false).unwrap() };
        let w = World { root, here };
        for (place, id) in [("data", "eyecansee"), ("sys", "papers"), ("sys", "other")] {
            w.install(place, id);
        }
        for d in ["gnome", "kde"] {
            std::fs::write(w.root.join(format!("sys/applications/{d}-mimeapps.list")), "[Default Applications]\napplication/pdf=papers.desktop\n").unwrap();
        }
        w
    }

    /// A program `id`, with its desktop file in `place`.
    fn install(&self, place: &str, id: &str) {
        self.desktop(place, id, &format!("Exec={id} %f\n"));
        let bin = self.root.join("bin").join(id);
        std::fs::write(&bin, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&bin, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }

    fn desktop(&self, place: &str, id: &str, rest: &str) {
        std::fs::write(self.root.join(place).join(format!("applications/{id}.desktop")), format!("[Desktop Entry]\nType=Application\nName={id}\n{rest}")).unwrap();
    }

    fn list(&self) -> PathBuf {
        self.root.join("config").join(LIST)
    }

    fn write(&self, text: &str) {
        std::fs::write(self.list(), text).unwrap();
    }

    fn read(&self) -> String {
        std::fs::read_to_string(self.list()).unwrap()
    }

    /// The program that opens the PDFs.
    fn opens(&self) -> Option<String> {
        self.here.places.chosen().map(|(_, id)| id)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The lists a user may have, each with the program that opens the PDFs before.
const LISTS: &[(&str, &str)] = &[
    ("# mine\n\n[Default Applications]\nimage/png=other.desktop\napplication/pdf=other.desktop\n# after\ntext/plain=papers.desktop;\n\n[Added Associations]\napplication/pdf=other.desktop;papers.desktop;\n", "other.desktop"),
    ("[Added Associations]\nimage/png=other.desktop;\n\n[Default Applications]\nimage/png=other.desktop\n\n[Removed Associations]\nimage/gif=other.desktop;\n", "papers.desktop"),
    ("[Default Applications]\napplication/pdf=gone.desktop;other.desktop;\n", "other.desktop"),
    ("[Default Applications]\napplication/pdf=papers.desktop;eyecansee.desktop\n", "papers.desktop"),
    ("[Default Applications]\r\napplication/pdf=other.desktop\r\nimage/png=other.desktop\r\n", "other.desktop"),
    ("[Default Applications]\napplication/pdf=papers.desktop\napplication/pdf=other.desktop\n", "other.desktop"),
    ("[Default Applications]\n#application/pdf=eyecansee.desktop\nimage/png=other.desktop", "papers.desktop"),
    ("[Default Applications]\napplication/pdf = other.desktop", "other.desktop"),
    ("[Added Associations]\nimage/png=other.desktop;", "papers.desktop"),
];

/// Ticked, EyeCanSee opens the PDFs and every other line is as it was, in its place; unticked, the
/// program of before opens them again and the line is as it was.
#[test]
fn ticked_and_unticked_the_list_is_as_before() {
    let w = World::new("round", "GNOME");
    for (text, program) in LISTS {
        w.write(text);
        assert_eq!(w.opens().as_deref(), Some(*program), "before: {text:?}");
        w.here.set(true).unwrap();
        assert!(w.here.is_default(), "ticked: {text:?}");
        let ticked = w.read();
        let others = |t: &str| t.lines().filter(|l| !l.starts_with(TYPE) && !l.is_empty()).map(str::to_string).collect::<Vec<_>>();
        assert!(others(&ticked).starts_with(&others(text)), "the other lines: {text:?} -> {ticked:?}");
        w.here.set(false).unwrap();
        assert_eq!(w.opens().as_deref(), Some(*program), "unticked: {text:?}");
        let back = w.read();
        assert!(back.trim_end().starts_with(text.trim_end()), "{text:?} -> {back:?}");
        if text.ends_with('\n') && text.contains(DEFAULT) {
            assert_eq!(back, *text, "byte for byte");
        }
    }
}

/// The line itself: our name in front of the program of before; alone where there was none.
#[test]
fn the_program_of_before_stays_in_the_line() {
    let w = World::new("line", "GNOME");
    w.write("[Default Applications]\napplication/pdf=other.desktop\n");
    w.here.set(true).unwrap();
    assert_eq!(w.read(), "[Default Applications]\napplication/pdf=eyecansee.desktop;other.desktop\n");
    // Without a file: one is made, with the line only.
    std::fs::remove_file(w.list()).unwrap();
    w.here.set(true).unwrap();
    assert_eq!(w.read(), "[Default Applications]\napplication/pdf=eyecansee.desktop\n");
    w.here.set(false).unwrap();
    assert_eq!((w.read().as_str(), w.opens().as_deref()), ("[Default Applications]\n", Some("papers.desktop")));
}

/// The program of before uninstalled meanwhile: only our name goes, the system decides. EyeCanSee
/// uninstalled while it was the default: the program of before opens them again by itself.
#[test]
fn programs_uninstalled_meanwhile() {
    let w = World::new("gone", "GNOME");
    w.write("[Default Applications]\napplication/pdf=other.desktop\n");
    w.here.set(true).unwrap();
    std::fs::remove_file(w.root.join("sys/applications/other.desktop")).unwrap();
    w.here.set(false).unwrap();
    assert_eq!(w.opens().as_deref(), Some("papers.desktop"), "the system's");
    w.install("sys", "other");
    w.here.set(true).unwrap();
    std::fs::remove_file(w.root.join("data/applications/eyecansee.desktop")).unwrap();
    assert_eq!(w.opens().as_deref(), Some("other.desktop"), "EyeCanSee uninstalled");
}

/// Another program chosen by hand after the box was ticked (GNOME writes the line anew, others put
/// theirs in front): the box is off, and nothing here touches that choice.
#[test]
fn another_program_chosen_since_is_not_touched() {
    let w = World::new("since", "GNOME");
    for text in ["[Default Applications]\napplication/pdf=other.desktop\n", "[Default Applications]\napplication/pdf=other.desktop;eyecansee.desktop;papers.desktop\n"] {
        w.here.set(true).unwrap();
        w.write(text);
        assert!(!w.here.is_default(), "the box shows what the system has");
        w.here.set(false).unwrap();
        assert_eq!(w.read(), text);
    }
}

/// A list of the desktop's own in the user's folder comes first: the choice goes there too, only
/// where it has one for the PDFs, and comes out of both.
#[test]
fn the_list_of_the_desktop_comes_first() {
    let w = World::new("gnome", "ubuntu:GNOME");
    let own = w.root.join("config/gnome-mimeapps.list");
    let text = "[Default Applications]\napplication/pdf=other.desktop\n";
    std::fs::write(&own, text).unwrap();
    w.here.set(true).unwrap();
    assert!(w.here.is_default());
    assert!(w.read().contains("application/pdf=eyecansee.desktop"), "for the other desktops");
    w.here.set(false).unwrap();
    assert_eq!((std::fs::read_to_string(&own).unwrap().as_str(), w.read().as_str()), (text, "[Default Applications]\n"));
    let chosen = "[Default Applications]\napplication/pdf=other.desktop;eyecansee.desktop\n";
    std::fs::write(&own, "[Default Applications]\napplication/pdf=eyecansee.desktop\n").unwrap();
    w.write(chosen);
    w.here.set(false).unwrap();
    assert_eq!(w.read(), chosen, "another program chosen since for the other desktops");
    let without = "[Default Applications]\nimage/png=other.desktop\n";
    std::fs::write(&own, without).unwrap();
    w.here.set(true).unwrap();
    assert_eq!(std::fs::read_to_string(&own).unwrap(), without, "nothing to say about the PDFs: not touched");
}

/// A list where older programs wrote it, among the user's desktop files: unticking clears our name
/// there too, or EyeCanSee would go on opening the PDFs.
#[test]
fn the_list_of_older_programs() {
    let w = World::new("older", "GNOME");
    let old = w.root.join("data/applications/mimeapps.list");
    std::fs::write(&old, "[Default Applications]\napplication/pdf=eyecansee.desktop;other.desktop\n").unwrap();
    assert!(w.here.is_default());
    w.here.set(false).unwrap();
    assert_eq!((std::fs::read_to_string(&old).unwrap().as_str(), w.opens().as_deref()), ("[Default Applications]\napplication/pdf=other.desktop\n", Some("other.desktop")));
}

/// KDE opens a type also by an association the user added (tried with KDE's own library, 12/12):
/// the box is on, and unticking it takes our name away there too; on GNOME it stays, as it does
/// not decide.
#[test]
fn an_association_added_decides_on_kde() {
    let text = "[Added Associations]\napplication/pdf=eyecansee.desktop;papers.desktop;\n";
    let w = World::new("kde", "KDE");
    w.write(text);
    assert!(w.here.is_default());
    w.here.set(false).unwrap();
    assert_eq!((w.read().as_str(), w.opens().as_deref()), ("[Added Associations]\napplication/pdf=papers.desktop;\n", Some("papers.desktop")));
    let g = World::new("kde-not", "GNOME");
    g.write(text);
    assert!(!g.here.is_default());
    g.here.set(true).unwrap();
    g.here.set(false).unwrap();
    assert!(g.read().starts_with(text), "{:?}", g.read());
}

/// A list that cannot be read as text, one that may not be written and a folder in its place: an
/// error, and nothing changed. No file is ever left empty or half written.
#[test]
fn a_list_not_readable_or_not_writable_stays() {
    let w = World::new("stays", "GNOME");
    let odd = b"[Default Applications]\nimage/png=\xff.desktop\n";
    std::fs::write(w.list(), odd).unwrap();
    assert!(w.here.set(true).is_err());
    assert_eq!(std::fs::read(w.list()).unwrap(), odd);
    let text = "[Default Applications]\nimage/png=other.desktop\n";
    w.write(text);
    let mut rights = std::fs::metadata(w.list()).unwrap().permissions();
    rights.set_readonly(true);
    std::fs::set_permissions(w.list(), rights).unwrap();
    assert!(w.here.set(true).is_err());
    assert_eq!(w.read(), text);
    std::fs::remove_file(w.list()).unwrap();
    std::fs::create_dir(w.list()).unwrap();
    assert!(w.here.set(true).is_err());
    assert!(w.list().is_dir());
    let left: Vec<_> = std::fs::read_dir(w.root.join("config")).unwrap().flatten().map(|f| f.file_name()).collect();
    assert_eq!(left, [LIST], "no temporary file left");
}

/// The lists go back as they were when the choice does not come out in full: the desktop's own
/// list cannot be written, or the system would open the PDFs with another program all the same.
#[test]
fn all_or_nothing() {
    let w = World::new("all", "GNOME");
    let text = "[Default Applications]\nimage/png=other.desktop\n";
    w.write(text);
    #[cfg(unix)]
    std::fs::set_permissions(w.list(), std::os::unix::fs::PermissionsExt::from_mode(0o640)).unwrap();
    let own = w.root.join("config/gnome-mimeapps.list");
    std::fs::write(&own, "[Default Applications]\napplication/pdf=other.desktop\n").unwrap();
    // Not started by anything that is there: every desktop passes over it.
    std::fs::remove_file(w.root.join("bin/eyecansee")).unwrap();
    assert!(w.here.set(true).is_err());
    assert_eq!((w.read().as_str(), w.opens().as_deref()), (text, Some("other.desktop")));
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(w.list()).unwrap().permissions()) & 0o777, 0o640, "its rights too");
    // Without a list before: none after.
    std::fs::remove_file(w.list()).unwrap();
    assert!(w.here.set(true).is_err());
    assert!(!w.list().exists());
}

/// A link to the list kept elsewhere (dotfiles) stays a link, the file it leads to changes, with
/// its rights.
#[cfg(unix)]
#[test]
fn a_link_is_followed() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new("link", "GNOME");
    let kept = w.root.join("kept.list");
    std::fs::write(&kept, "[Default Applications]\n").unwrap();
    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o644)).unwrap();
    std::os::unix::fs::symlink(&kept, w.list()).unwrap();
    w.here.set(true).unwrap();
    assert!(std::fs::symlink_metadata(w.list()).unwrap().is_symlink());
    assert!(std::fs::read_to_string(&kept).unwrap().contains(US));
    assert_eq!(std::fs::metadata(&kept).unwrap().permissions().mode() & 0o777, 0o644);
}

/// The desktop file that starts this copy: the package's when it starts this very program, not
/// another copy; with the file to open; not one hidden or out of the menu.
#[cfg(not(windows))]
#[test]
fn the_desktop_file_that_starts_this_copy() {
    let w = World::new("starts", "GNOME");
    let own = format!("{}.desktop", crate::test_copy::NAME);
    let running = |exe: &str| Running { exe: w.root.join(exe), appimage: None };
    let named = |rest: &str| w.desktop("data", crate::test_copy::NAME, rest);
    named("Exec=eyecansee %f\n");
    assert_eq!(w.here.places.starts(&running("bin/eyecansee")), Some(own.clone()), "by its name, in PATH");
    assert_eq!(w.here.places.starts(&running("target/release/eyecansee")), None, "a build started from its folder");
    named(&format!("Exec=env A=1 \"{}\" %U\n", w.root.join("bin/eyecansee").display()));
    assert_eq!(w.here.places.starts(&running("bin/eyecansee")), Some(own), "by its path, in quotes");
    for rest in ["Exec=other %f\n", "Exec=eyecansee\n", "Exec=eyecansee %f\nHidden=true\n", "Exec=eyecansee %f\nNoDisplay=true\n", "Exec=missing %f\n", ""] {
        named(rest);
        assert_eq!(w.here.places.starts(&running("bin/eyecansee")), None, "{rest:?}");
    }
}

/// The red copy is started by `avvia.sh` next to its program, as `install-linux.sh` writes it.
#[test]
fn the_red_copy_is_started_by_its_script() {
    let w = World::new("red", "GNOME");
    std::fs::write(w.root.join("bin/avvia.sh"), "").unwrap();
    w.desktop("data", crate::test_copy::NAME, &format!("Exec={} %f\n", w.root.join("bin/avvia.sh").display()));
    let found = w.here.places.starts(&Running { exe: w.root.join("bin/eyecansee"), appimage: None });
    assert_eq!(found.is_some(), cfg!(feature = "test-copy"));
    assert!(include_str!("../../tools/test-copy/install-linux.sh").contains("\nExec=$DIR/avvia.sh %f\n"));
}

/// An AppImage: whatever desktop file of the menu starts that AppImage, not one of another, nor the
/// one inside it.
#[cfg(not(windows))]
#[test]
fn an_appimage_only_from_the_menu() {
    let w = World::new("appimage", "GNOME");
    let file = w.root.join("EyeCanSee made up.AppImage");
    std::fs::write(&file, "").unwrap();
    let running = Running { exe: w.root.join("mount/usr/bin/eyecansee"), appimage: Some(file.clone()) };
    w.desktop("data", "eyecansee", "Exec=eyecansee %f\n");
    assert_eq!(w.here.places.starts(&running), None, "not in the menu");
    w.desktop("data", "appimagekit_made_up-EyeCanSee", &format!("Exec=\"{}\" %f\n", file.display()));
    assert_eq!(w.here.places.starts(&running).as_deref(), Some("appimagekit_made_up-EyeCanSee.desktop"));
}

/// Audit 15/12 P.2: an AppImage not in the menu reads the desktop files of the menu once, not again
/// at every look while its folders stay as they were; one added since is found, the one found is
/// looked at again alone, and changed in its place it no longer counts.
#[cfg(not(windows))]
#[test]
fn an_appimage_reads_the_menu_once() {
    let w = World::new("appimage-once", "GNOME");
    let file = w.root.join("EyeCanSee made up.AppImage");
    std::fs::write(&file, "").unwrap();
    let running = Running { exe: w.root.join("mount/usr/bin/eyecansee"), appimage: Some(file.clone()) };
    let (places, mut found) = (&w.here.places, None);
    let looks = || LOOKS.with(std::cell::Cell::get);
    // A folder of the menu changed: its time set here, as two writes may come in the same tick.
    let changed = || std::fs::File::open(w.root.join("data/applications")).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000)).unwrap();
    assert_eq!(places.starts_kept(&running, &mut found), None, "not in the menu");
    let once = looks();
    assert!(once >= 3, "{once} desktop files looked at");
    for _ in 0..3 {
        assert_eq!(places.starts_kept(&running, &mut found), None);
    }
    assert_eq!(looks(), once, "read again with nothing changed");
    let id = "appimagekit_made_up-EyeCanSee";
    w.desktop("data", id, &format!("Exec=\"{}\" %f\n", file.display()));
    changed();
    let ours = Some(format!("{id}.desktop"));
    assert_eq!(places.starts_kept(&running, &mut found), ours, "put in the menu since");
    let before = looks();
    assert_eq!(places.starts_kept(&running, &mut found), ours);
    assert_eq!(looks(), before + 1, "the one found, alone");
    w.desktop("data", id, "Exec=other %f\n");
    changed();
    assert_eq!(places.starts_kept(&running, &mut found), None, "changed in its place");
}

/// The folders from the environment: those of the specification where nothing is set; in the
/// Flatpak the system's settings, not the sandbox's.
#[test]
fn folders_from_the_environment() {
    let of = |vars: &[(&str, &str)], flatpak| Places::of(|v| vars.iter().find(|(k, _)| *k == v).map(|(_, x)| x.into()), flatpak);
    assert!(of(&[], false).is_none(), "no home");
    if cfg!(windows) {
        return;
    }
    let p = of(&[("HOME", "/h"), ("XDG_CONFIG_HOME", ""), ("XDG_CURRENT_DESKTOP", "ubuntu:GNOME")], false).unwrap();
    assert_eq!((p.config, p.desktops), (PathBuf::from("/h/.config"), vec!["ubuntu".to_string(), "gnome".into()]));
    assert_eq!(p.apps, ["/h/.local/share/applications", "/usr/local/share/applications", "/usr/share/applications"].map(PathBuf::from));
    assert_eq!(p.after[0], PathBuf::from("/etc/xdg"));
    let sandbox = [("HOME", "/h"), ("XDG_CONFIG_HOME", "/h/.var/app/x/config"), ("XDG_DATA_HOME", "/h/.var/app/x/data")];
    let p = of(&sandbox, true).unwrap();
    assert_eq!((p.config.as_path(), p.after.as_slice()), (Path::new("/h/.config"), &[PathBuf::from("/h/.local/share/applications")][..]));
    assert!(p.works("org.example.Anything.desktop"), "the programs of the system are not all seen from inside");
    let p = of(&[&sandbox[..], &[("HOST_XDG_CONFIG_HOME", "/elsewhere")]].concat(), true).unwrap();
    assert_eq!(p.config, PathBuf::from("/elsewhere"));
}

/// In the Flatpak the box is there only while it may write the user's files, as its manifest asks.
#[test]
fn the_flatpak_needs_the_users_files() {
    assert!(writes_home("[Context]\nshared=network;\nfilesystems=xdg-run/gvfs;host;\n"));
    assert!(writes_home("[Context]\nfilesystems=home;\n"));
    for info in ["[Context]\nfilesystems=xdg-run/gvfs;host:ro;\n", "[Context]\nshared=network;\n", ""] {
        assert!(!writes_home(info), "{info:?}");
    }
    assert!(include_str!("../../flatpak/io.github.IoSonoPiero.EyeCanSee.yml").contains("- --filesystem=host "));
}

/// EyeCanSee never becomes the default by itself (Piero, 12/12): no desktop file of ours declares
/// the PDFs, which would be enough where nobody chose a reader.
#[test]
fn no_desktop_file_declares_the_pdfs() {
    assert!(!include_str!("../../assets/eyecansee.desktop").contains(TYPE));
    // The red copy takes the types of that one.
    assert!(!include_str!("../../tools/test-copy/install-linux.sh").contains(TYPE));
}

/// The tests never reach the user's lists: outside a folder made for them there is no copy.
#[test]
fn no_copy_in_the_users_folders() {
    if !own_folders() {
        assert!(here().is_none() && shown().is_none() && !ask_at_start());
    }
}

/// GNOME's own tool and `xdg-mime` say the same as `chosen`, on every list, ticked and not, in the
/// folders of the test.
#[cfg(target_os = "linux")]
#[test]
fn the_systems_tools_agree() {
    let w = World::new("tools", "GNOME");
    let ask = |program: &str, args: &[&str]| {
        let r = &w.root;
        let mut c = std::process::Command::new(program);
        c.args(args).env_clear().env("LANG", "C").env("HOME", r).env("XDG_CONFIG_HOME", r.join("config")).env("XDG_DATA_HOME", r.join("data"));
        c.env("XDG_DATA_DIRS", r.join("sys")).env("XDG_CONFIG_DIRS", r.join("etc")).env("XDG_CURRENT_DESKTOP", "GNOME").env("PATH", format!("{}:/usr/bin:/bin", r.join("bin").display()));
        c.output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let agree = |when: &str| {
        let ours = w.opens().unwrap();
        let mut asked = 0;
        // Two lines for the same type: GNOME and KDE take the last, `xdg-mime` the first.
        let twice = values(&w.read(), DEFAULT).count() > 1 && ours != US;
        for (program, args) in [("gio", &["mime", TYPE][..]), ("xdg-mime", &["query", "default", TYPE])] {
            let Some(said) = ask(program, args).filter(|_| !(twice && program == "xdg-mime")) else { continue };
            assert!(said.lines().next().is_some_and(|l| l.ends_with(&ours)), "{program}, {when}: {said:?}, here {ours}");
            asked += 1;
        }
        asked
    };
    let mut asked = 0;
    for (text, _) in LISTS {
        // `xdg-mime` reads neither `\r` nor spaces around `=`.
        if text.contains('\r') || text.contains(" = ") {
            continue;
        }
        w.write(text);
        asked += agree(text);
        w.here.set(true).unwrap();
        asked += agree("ticked");
        w.here.set(false).unwrap();
        asked += agree("unticked");
    }
    if asked == 0 {
        crate::test_skip::say("SKIPPED the_systems_tools_agree: neither gio nor xdg-mime here");
    }
}
