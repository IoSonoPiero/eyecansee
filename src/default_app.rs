//! EyeCanSee as the default app on Windows (#325). Windows lets only the user choose the app that
//! opens a type of file: EyeCanSee registers itself with the types it opens (the installer, the
//! Store package, the test copy's script) and opens the Windows page where the user chooses.

use crate::desktop_icon::Copy;

/// Where Windows keeps the registration of a copy installed by a program (Inno Setup, the test
/// copy's script): `Software\RegisteredApplications` of the user or of the PC.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Hive {
    User,
    Machine,
}

/// What **Make EyeCanSee the default…** does in this copy.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Way {
    /// Opens this address: the Default apps page of Windows on EyeCanSee.
    Open(String),
    /// Windows does not know this copy (the zip copy, or an installed one whose registration is
    /// gone): a message says how to choose EyeCanSee from a file.
    Explain,
}

/// The name of the copy in `RegisteredApplications`, as the installer and the test copy's script
/// write it: the same as its desktop icon.
pub(crate) fn name(copy: Copy) -> &'static str {
    crate::desktop_icon::base_name(copy)
}

/// What the button does, from the copy, the AUMID of the Store package and where the name of the
/// copy is registered. Windows 11 opens the page of the app named by the parameter (from the
/// update of April 2023, Microsoft, "Launch the Default Apps settings page"); an older Windows
/// opens Default apps. The Store package is known by its AUMID; without it, Default apps.
pub(crate) fn way(copy: Copy, aumid: Option<&str>, registered: impl Fn(Hive) -> bool) -> Way {
    let open = |key: &str, value: &str| Way::Open(format!("ms-settings:defaultapps?{key}={}", escape(value)));
    match copy {
        Copy::Store => aumid.map_or_else(|| Way::Open("ms-settings:defaultapps".into()), |a| open("registeredAUMID", a)),
        Copy::Zip => Way::Explain,
        Copy::Installer | Copy::Test => {
            if registered(Hive::User) {
                open("registeredAppUser", name(copy))
            } else if registered(Hive::Machine) {
                open("registeredAppMachine", name(copy))
            } else {
                Way::Explain
            }
        }
    }
}

/// The first build of Windows 11 (21H2); Windows 10 stops at 19045.
const WINDOWS_11: u32 = 22_000;

/// Whether `build` (`CurrentBuildNumber` in the registry) is of a Windows before 11, which opens
/// the general Default apps page whatever the address names. Not known: as Windows 11.
fn before_11(build: Option<&str>) -> bool {
    build.and_then(|b| b.trim().parse::<u32>().ok()).is_some_and(|b| b < WINDOWS_11)
}

/// Whether uxtheme's function number 104 may be called on `build`: it is known from Windows 10 1809
/// on, and what has that number before is not (audit 30/12 N30.d1). Not known: no.
#[cfg(any(windows, test))]
fn refreshes(build: Option<&str>) -> bool {
    build.and_then(|b| b.trim().parse::<u32>().ok()).is_some_and(|b| b >= 17_763)
}

/// `refreshes` on this Windows (`system_theme::registry`).
#[cfg(windows)]
pub(crate) fn uxtheme_refreshes() -> bool {
    refreshes(registry::build().as_deref())
}

/// Whether the button opens the general page here, asked of Windows once. In the debug page on
/// Linux: `EYECANSEE_DEFAULT_PAGE=10`.
pub(crate) fn general_page() -> bool {
    static HERE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HERE.get_or_init(|| before_11(registry::build().as_deref()) || (debug_shown() && std::env::var_os("EYECANSEE_DEFAULT_PAGE").is_some_and(|v| v == "10")))
}

/// The hint of the button in the Options; `general`: `general_page`.
pub(crate) fn hint(general: bool) -> &'static str {
    if general { "default-app-hint-w10" } else { "default-app-hint" }
}

/// A value of the address, escaped as `Uri.EscapeDataString` does: the unreserved characters of
/// RFC 3986 as they are, every other byte as `%XX`.
fn escape(value: &str) -> String {
    value.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The message of `Way::Explain`: how to choose `copy`, in `folder`, from a file. The zip copy
/// writes nothing to the system; another copy had a registration that is gone (audit 6/12 C.4).
pub(crate) fn explain(i18n: &crate::i18n::I18n, folder: &std::path::Path, copy: Copy) -> String {
    let id = if copy == Copy::Zip { "default-app-explain" } else { "default-app-explain-gone" };
    i18n.t_args(id, &[("folder", &crate::save_dialogs::md(&folder.display().to_string()))])
}

/// Debug builds and those of the pictures (`shots`), on Linux: `EYECANSEE_DEFAULT_PAGE=1` shows the page of the
/// first-start window and the button of the Options, which then shows the message; `=10` with the
/// texts of Windows 10.
fn debug_shown() -> bool {
    cfg!(any(debug_assertions, feature = "shots")) && std::env::var_os("EYECANSEE_DEFAULT_PAGE").is_some()
}

/// Whether Options > General shows the button: Windows, in the copies that can have a desktop
/// icon (`desktop_icon::me`).
pub(crate) fn offered() -> bool {
    crate::desktop_icon::me().is_some() || debug_shown()
}

/// What the button does here; `None` where there is no button: off Windows, a development build.
pub(crate) fn here() -> Option<Way> {
    let Some(me) = crate::desktop_icon::me() else {
        return debug_shown().then_some(Way::Explain);
    };
    Some(way(me.copy, me.aumid.as_deref(), |hive| registry::has(hive, name(me.copy))))
}

/// Whether the first-start window shows its page: in a copy Windows knows (Debug only, for the
/// screenshots on Linux: `EYECANSEE_DEFAULT_PAGE=1`).
pub(crate) fn ask_at_start() -> bool {
    if debug_shown() {
        return true;
    }
    matches!(here(), Some(Way::Open(_)))
}

/// Whether .pdf files open with this copy already (Windows): then the page that goes with the PDF
/// engine is not shown. Only asked of Windows (`AssocQueryStringW`, which follows the user's
/// choice), never written.
pub(crate) fn opens_pdfs() -> bool {
    #[cfg(windows)]
    {
        let same = |a: std::path::PathBuf, b: std::path::PathBuf| a.canonicalize().ok().zip(b.canonicalize().ok()).is_some_and(|(a, b)| a == b);
        program_of(".pdf").zip(std::env::current_exe().ok()).is_some_and(|(a, b)| same(a, b))
    }
    #[cfg(not(windows))]
    false
}

/// The program that opens the files ending in `ext`, as Windows has it now.
#[cfg(windows)]
fn program_of(ext: &str) -> Option<std::path::PathBuf> {
    use windows::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW};
    use windows::core::{HSTRING, PCWSTR, PWSTR};
    let mut text = vec![0u16; 1024];
    let mut len = text.len() as u32;
    // SAFETY: the buffer is `len` characters long; Windows writes the text with its final NUL and
    // its length in `len`; a longer one is an error, not cut short.
    let found = unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, &HSTRING::from(ext), PCWSTR::null(), Some(PWSTR(text.as_mut_ptr())), &mut len) };
    found.ok().ok()?;
    let end = text.iter().position(|c| *c == 0)?;
    Some(std::path::PathBuf::from(String::from_utf16_lossy(&text[..end])))
}

/// Opens the address of `Way::Open`, through the handler Windows registered for it.
pub(crate) fn open(uri: &str) -> Result<(), String> {
    log!("default app: opening {uri}");
    crate::update::open_uri(uri)
}

impl crate::App {
    /// **Make EyeCanSee the default…** in Options > General: opens the Windows page, or says how
    /// to choose EyeCanSee from a file where Windows does not know this copy; a failure in a
    /// message.
    pub(crate) fn make_default(&mut self) {
        let Some(way) = here() else { return };
        log!("default app: {way:?}");
        let (text, warning) = match way {
            Way::Open(uri) => match open(&uri) {
                Ok(()) => return,
                Err(e) => (format!("{}\n\n{}", self.i18n.t("default-app-failed"), self.i18n.told(&e)), true),
            },
            Way::Explain => {
                let exe = std::env::current_exe().unwrap_or_default();
                // The debug page on Linux (`debug_shown`) has no copy: the zip copy's message.
                let copy = crate::desktop_icon::me().map_or(Copy::Zip, |me| me.copy);
                (explain(&self.i18n, exe.parent().unwrap_or(&exe), copy), false)
            }
        };
        let notice = crate::save_dialogs::Notice::new(self.i18n.t("default-app-title"), text);
        self.notice = Some(crate::save_dialogs::Notice { warning, help: Some("help:options"), ..notice });
    }
}

#[cfg(windows)]
mod registry {
    use super::Hive;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};

    /// Whether `Software\RegisteredApplications` of `hive` has the value `name`.
    pub(super) fn has(hive: Hive, name: &str) -> bool {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (key, value) = (wide(r"Software\RegisteredApplications"), wide(name));
        let root = if hive == Hive::User { HKEY_CURRENT_USER } else { HKEY_LOCAL_MACHINE };
        // SAFETY: both strings end with a NUL; no buffer for the data: only whether it is there.
        let read = unsafe { RegGetValueW(root, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
        read == ERROR_SUCCESS
    }

    /// The build of Windows, as the registry has it ("19045").
    pub(super) fn build() -> Option<String> {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (key, value) = (wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), wide("CurrentBuildNumber"));
        let mut text = [0u16; 32];
        let mut bytes = std::mem::size_of_val(&text) as u32;
        // SAFETY: both strings end with a NUL; the buffer is `bytes` long, and a longer value is
        // an error, not cut short.
        let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), text.as_mut_ptr().cast(), &mut bytes) };
        let end = text.iter().position(|c| *c == 0)?;
        (read == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&text[..end]))
    }
}

/// Off Windows `desktop_icon::me` is `None`: never reached.
#[cfg(not(windows))]
mod registry {
    pub(super) fn has(_hive: super::Hive, _name: &str) -> bool {
        false
    }
    pub(super) fn build() -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// The page of each copy: the Store by its AUMID, escaped; the installer and the test copy by
    /// the name they registered, of the user first; the zip copy and a copy not registered get the
    /// message.
    #[test]
    fn the_page_of_each_copy() {
        let page = |s: &str| Way::Open(format!("ms-settings:defaultapps?{s}"));
        assert_eq!(way(Copy::Store, Some("Maker.App_abc!App"), |_| false), page("registeredAUMID=Maker.App_abc%21App"));
        assert_eq!(way(Copy::Store, None, |_| false), Way::Open("ms-settings:defaultapps".into()));
        assert_eq!(way(Copy::Installer, None, |_| true), page("registeredAppUser=EyeCanSee"));
        assert_eq!(way(Copy::Installer, None, |h| h == Hive::Machine), page("registeredAppMachine=EyeCanSee"));
        assert_eq!(way(Copy::Test, None, |h| h == Hive::User), page("registeredAppUser=EyeCanSee%20prova"));
        assert_eq!(way(Copy::Installer, None, |_| false), Way::Explain);
        assert_eq!(way(Copy::Zip, None, |_| true), Way::Explain);
    }

    /// W10P: Windows 10 (up to build 19045) opens the general page, Windows 11 (from 22000) the one
    /// of EyeCanSee; a build that cannot be read counts as Windows 11.
    #[test]
    fn windows_10_opens_the_general_page() {
        for (build, general) in [("10240", true), ("19045", true), ("21999", true), ("22000", false), ("26200", false), ("", false), ("x", false)] {
            assert_eq!(before_11(Some(build)), general, "{build}");
        }
        assert!(!before_11(None));
        assert_eq!((hint(true), hint(false)), ("default-app-hint-w10", "default-app-hint"));
        #[cfg(windows)]
        assert!(registry::build().is_some_and(|b| b.parse::<u32>().is_ok()), "{:?}", registry::build());
    }

    /// Audit 30/12 N30.d1: before Windows 10 1809, or on a build that cannot be read, uxtheme is not asked.
    #[test]
    fn uxtheme_refreshed_from_1809() {
        assert_eq!(["17134", "17763", "26200", "", "x"].map(|b| refreshes(Some(b))), [false, true, true, false, false]);
        assert!(!refreshes(None));
    }

    /// W10P: the texts of Windows 10 name the link and the button of its page, in bold; those
    /// of Windows 11 do not.
    #[test]
    fn the_texts_of_windows_10() {
        for (lang, link, manage) in [("en", "**Set defaults by app**", "**Manage**"), ("it", "**Configura le impostazioni predefinite in base all'app**", "**Gestisci**")] {
            let i18n = crate::i18n::I18n::new(lang);
            for id in ["default-app-hint", "default-app-opened", "default-app-text"] {
                let (now, ten) = (i18n.t(id), i18n.t(&format!("{id}-w10")));
                assert!(ten.contains(link) && ten.contains("**EyeCanSee**") && ten.contains(manage), "{lang} {id}: {ten}");
                assert!(!now.contains("**"), "{lang} {id}: {now}");
            }
            assert_eq!(i18n.t("default-app-text").lines().next(), i18n.t("default-app-text-w10").lines().next(), "{lang}");
            // Drawn with the names in the bold font, without the asterisks.
            let (ctx, _) = crate::addons_ui::tests::headless();
            crate::addons_ui::tests::frame(&ctx, Vec::new(), |ui| {
                let job = crate::save_dialogs::rich(ui, &i18n.t(hint(true)));
                let bold = |f: &eframe::egui::text::LayoutSection| f.format.font_id.family == eframe::egui::FontFamily::Name(crate::BOLD.into());
                let names: Vec<&str> = job.sections.iter().filter(|s| bold(s)).map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0]).collect();
                assert_eq!(names, [link.trim_matches('*'), "EyeCanSee", manage.trim_matches('*')], "{lang}");
                assert!(!job.text.contains('*'), "{lang}: {}", job.text);
            });
        }
    }

    /// The message of the zip copy names its folder in bold, in both languages, with the steps.
    #[test]
    fn the_message_of_the_zip_copy() {
        let folder = std::path::Path::new(r"C:\Tools\Eye_Can");
        for (lang, steps) in [("en", "**Open with > Choose another app**"), ("it", "**Apri con > Scegli un'altra app**")] {
            let text = explain(&crate::i18n::I18n::new(lang), folder, Copy::Zip);
            assert!(text.contains(&format!("**{}**", crate::save_dialogs::md(r"C:\Tools\Eye_Can"))), "{lang}: {text}");
            assert!(text.contains(steps) && text.contains("**eyecansee.exe**") && text.lines().count() == 4, "{lang}: {text}");
        }
    }

    /// Audit 6/12 C.4: a copy from the installer, or the test copy, whose registration is gone
    /// gets the same steps, without being told it is the zip copy.
    #[test]
    fn the_message_of_an_installed_copy_not_registered() {
        let folder = std::path::Path::new(r"C:\Program Files\EyeCanSee");
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let zip = explain(&i18n, folder, Copy::Zip);
            for copy in [Copy::Installer, Copy::Test] {
                let text = explain(&i18n, folder, copy);
                assert!(!text.to_lowercase().contains("zip"), "{lang}, {copy:?}: {text}");
                // Its first two lines say the registration is gone and how to put it back.
                assert_eq!(text.lines().skip(2).collect::<Vec<_>>(), zip.lines().skip(1).collect::<Vec<_>>(), "{lang}, {copy:?}: the same steps");
            }
        }
    }

    /// The test copy registers itself under the name the button looks for, in the user's hive.
    #[test]
    fn the_test_copy_registers_its_name() {
        let script = include_str!("../tools/test-copy/install-windows.ps1");
        assert!(script.contains(&format!("$name = \"{}\"", name(Copy::Test))), "install-windows.ps1");
        assert!(script.contains(r"HKCU:\Software\RegisteredApplications"), "install-windows.ps1");
    }

    /// The value of `Name: "…"` in a line of an Inno Setup section.
    fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
        let start = line.find(&format!("{name}: \""))? + name.len() + 3;
        line[start..].split('"').next()
    }

    /// The extensions of the lines whose key is `prefix` + extension + `suffix`, each with the
    /// value the test reads (`ValueName` or `ValueData`), from the installer's [Registry].
    fn keys(iss: &str, prefix: &str, suffix: &str, value: &str) -> BTreeMap<String, String> {
        iss.lines()
            .filter_map(|l| {
                let key = field(l, "Subkey")?.strip_prefix(prefix)?.strip_suffix(suffix)?;
                Some((key.to_string(), field(l, value).unwrap_or_default().to_string()))
            })
            .collect()
    }

    /// Every type in "Open with" is also in the capabilities that put EyeCanSee in Default apps,
    /// with the same ProgID, and has "Open with EyeCanSee" in the right-click menu; the Store
    /// package reads the same list (`tools/msix.ps1`).
    #[test]
    fn installer_registers_every_type() {
        let iss = include_str!("../tools/eyecansee.iss");
        let open_with = keys(iss, r"Software\Classes\.", r"\OpenWithProgids", "ValueName");
        assert_eq!(open_with.len(), 146, "the types of Open with");
        let caps: BTreeMap<String, String> = iss
            .lines()
            .filter(|l| field(l, "Subkey") == Some(r"Software\EyeCanSee\Capabilities\FileAssociations"))
            .map(|l| (field(l, "ValueName").unwrap().trim_start_matches('.').to_string(), field(l, "ValueData").unwrap().to_string()))
            .collect();
        assert_eq!(caps, open_with, "Capabilities\\FileAssociations");
        let verbs = keys(iss, r"Software\Classes\SystemFileAssociations\.", r"\shell\EyeCanSee\command", "ValueData");
        assert_eq!(verbs.keys().collect::<Vec<_>>(), open_with.keys().collect::<Vec<_>>(), "the verb");
        // Each verb starts the installed exe with the file: the two ProgIDs' "open" and the verbs.
        let command = r#"ValueData: """{app}\eyecansee.exe"" ""%1""""#;
        assert_eq!(iss.lines().filter(|l| l.contains(r#"\command"; "#) && l.contains(command)).count(), 2 + verbs.len(), "{command}");
        assert!(iss.contains(r#"Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "EyeCanSee"; ValueData: "Software\EyeCanSee\Capabilities"; Flags: uninsdeletevalue"#));
    }

    /// Formats EyeCanSee opens on Linux and not on Windows, left out of the installer: the
    /// official ImageMagick build for Windows has no XWD coder (guide, `formats.md`).
    const NOT_ON_WINDOWS: &[&str] = &["xwd"];

    /// Every format EyeCanSee opens (but audio, as in the `.desktop`, and `NOT_ON_WINDOWS`) is in
    /// "Open with" of the installer, videos with `EyeCanSee.Video` and the rest with
    /// `EyeCanSee.Image`, and the installer offers EyeCanSee for no other extension (WX: 72 were
    /// missing, among them WMV, MPEG, 3GP, the rarer camera RAW files and the ImageMagick formats).
    #[test]
    fn installer_lists_every_format() {
        use crate::decode::{is_audio, is_media, is_video};
        let file = |e: &str| format!("x.{e}");
        let listed: Vec<String> = crate::decode::desktop_types::listed()
            .into_iter()
            .filter(|e| !is_audio(&file(e)) && !NOT_ON_WINDOWS.contains(&e.as_str()))
            .chain(["pdf".to_string()])
            .collect();
        let open_with = keys(include_str!("../tools/eyecansee.iss"), r"Software\Classes\.", r"\OpenWithProgids", "ValueName");
        let mut wrong = Vec::new();
        for e in listed.iter().filter(|e| is_media(&file(e)) || *e == "pdf") {
            let progid = if is_video(&file(e)) { "EyeCanSee.Video" } else { "EyeCanSee.Image" };
            match open_with.get(e) {
                Some(p) if p == progid => {}
                p => wrong.push(format!("{e}: {} in eyecansee.iss, {progid} wanted", p.map_or("missing", String::as_str))),
            }
        }
        wrong.extend(open_with.keys().filter(|e| !listed.contains(e)).map(|e| format!("{e}: in eyecansee.iss, not opened on Windows")));
        assert!(wrong.is_empty(), "eyecansee.iss and the formats differ:\n{}", wrong.join("\n"));
    }

    /// EyeCanSee is offered for PDFs and never takes them (Piero, 12/12/2026), nor any other type:
    /// the installer and the test copy's script write neither the default value of an extension
    /// nor the user's choice (`UserChoice`), and the Store package only lists the types.
    #[test]
    fn no_type_is_taken() {
        let iss = include_str!("../tools/eyecansee.iss");
        let wrong: Vec<&str> = iss
            .lines()
            .filter(|l| field(l, "Subkey").is_some_and(|k| k.starts_with(r"Software\Classes\.") && !k.ends_with(r"\OpenWithProgids")))
            .collect();
        assert!(wrong.is_empty(), "eyecansee.iss: {wrong:?}");
        let script = include_str!("../tools/test-copy/install-windows.ps1");
        let extension_keys: Vec<&str> = script.lines().filter(|l| l.contains(r"$classes\.$ext")).collect();
        assert!(extension_keys.len() == 1 && extension_keys[0].contains(r"\OpenWithProgids"), "install-windows.ps1: {extension_keys:?}");
        for (name, text) in [("eyecansee.iss", iss), ("install-windows.ps1", script), ("AppxManifest.xml", include_str!("../tools/msix/AppxManifest.xml"))] {
            assert!(!text.contains("UserChoice"), "{name}");
        }
    }
}
