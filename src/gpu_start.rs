//! A start with Vulkan that never drew (Windows): a broken Vulkan driver can bring the program
//! down inside its own code before the first frame, where no code of ours can catch it (Intel's
//! `igvk64.dll`, Store user report of 20/11). Before the window is made with Vulkan a mark is
//! written in the configuration folder (`vulkan-start`), and taken away once the first frame has
//! been drawn. A mark found at the next start means the last one with Vulkan ended before that:
//! this one goes back to DirectX 12, puts it back in the Options and says why (`App::new`).
//! Closing the program while it starts, or a second start while the first one is still slow to
//! draw, does the same: harmless, DirectX 12 is the default.
//! With DirectX 12 wgpu is asked for DirectX 12 alone, so a broken Vulkan driver is not even
//! loaded; every kind (Vulkan first, as `render_gpu::adapter_selector` sorts them) only where no
//! graphics card draws with DirectX 12. `WGPU_BACKEND` (`dx12`, `vulkan`) still wins over both.
//! Where no graphics card draws with DirectX 12 and Vulkan never drew, the driver does not work:
//! that is remembered (`driver-broken`), and every start draws with DirectX 12 alone, which is
//! then Windows' own software renderer (WARP, "Microsoft Basic Render Driver", in every Windows
//! 10 and 11); the start that finds it says to update the driver, in place of the tip of the
//! day, the starts after say nothing (audit A.2). No start goes back
//! to Vulkan by itself, so starts never alternate between a crash and a window. Choosing Vulkan in
//! the Options tries the card again; a card that draws with DirectX 12 (after an update) ends it
//! by itself. A window that cannot be made at all is told with a message of Windows (`no_window`).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::{egui, wgpu};

use crate::settings::{Graphics, Settings};

/// The mark's file, beside `settings.json` (the test copy has its own folder).
const MARK: &str = "vulkan-start";
/// The file that says the driver does not work, beside the mark.
const BROKEN: &str = "driver-broken";

/// This start wrote the mark: taken away after the first frame (`frame_drawn`).
static MARKED: AtomicBool = AtomicBool::new(false);
/// This start went back to DirectX 12 after a start with Vulkan that never drew.
static FELL_BACK: AtomicBool = AtomicBool::new(false);
/// The driver does not work: this start draws without the graphics card.
static BROKEN_NOW: AtomicBool = AtomicBool::new(false);
/// An earlier start found it so: this one says nothing (audit A.2).
static BROKEN_BEFORE: AtomicBool = AtomicBool::new(false);
/// The window has drawn a frame: an error of eframe after it is not of a window that cannot be made
/// (`no_window`).
static DREW: AtomicBool = AtomicBool::new(false);
/// The first pass of the window (`frame_drawn`), for the mark of a window hidden from the start:
/// from there, not from before the window, so a slow start keeps its mark until it draws.
static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
/// A start alive this long has got past loading the drivers: the mark goes away also without a
/// frame, as when the window starts minimised (no frame is drawn then).
const HIDDEN: std::time::Duration = std::time::Duration::from_secs(10);

/// What this start does with the graphics card.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// What wgpu is asked for; `None`: eframe's own choice (`WGPU_BACKEND`, or every kind).
    pub(crate) backends: Option<wgpu::Backends>,
    /// The mark is written before the window: Vulkan may be loaded.
    pub(crate) mark: bool,
    /// The last start with Vulkan ended before its first frame: back to DirectX 12.
    pub(crate) fell_back: bool,
    /// No card draws with DirectX 12 and Vulkan never drew: DirectX 12 alone (Windows' software
    /// renderer) at every start, until Vulkan is chosen again or a card draws with DirectX 12.
    pub(crate) broken: bool,
}

/// The plan for a start: on Windows only, where the choice exists. `env`: what `WGPU_BACKEND`
/// asks for; `marked_before`: the mark of an earlier start is still there; `broken_before`: the
/// driver was found not to work; `real_dx12`: a graphics card (not the software one) draws with
/// DirectX 12, asked only when it matters, at most once.
/// A mark found means DirectX 12 alone, also when the Options already say DirectX 12 and Vulkan
/// came in because no card drew with it: otherwise that computer would stop at every start. With
/// no card that draws with DirectX 12 that is the software renderer, and it stays (`broken`)
/// until Vulkan is chosen again (Vulkan in the Options with no mark: chosen after the fall back).
/// `WGPU_BACKEND` leaves the state as it is.
pub(crate) fn plan(windows: bool, graphics: Graphics, env: Option<wgpu::Backends>, marked_before: bool, broken_before: bool, real_dx12: impl FnOnce() -> bool) -> Plan {
    if !windows {
        return Plan::default();
    }
    let mut ask = Some(real_dx12);
    let mut known = None;
    let mut real = || *known.get_or_insert_with(|| ask.take().is_some_and(|f| f()));
    let fell_back = marked_before && graphics == Graphics::Vulkan;
    let retry = graphics == Graphics::Vulkan && !marked_before;
    let broken = if env.is_some() { broken_before } else { !retry && (marked_before || broken_before) && !real() };
    let dx12_only = env.is_none() && (marked_before || broken || (graphics == Graphics::Directx12 && real()));
    let backends = dx12_only.then_some(wgpu::Backends::DX12);
    let asked = backends.or(env).unwrap_or(wgpu::Backends::all());
    Plan { backends, mark: asked.contains(wgpu::Backends::VULKAN), fell_back, broken }
}

/// A graphics card draws with DirectX 12: the software one (Microsoft Basic Render Driver, which
/// wgpu lists as a CPU) does not count. Asked of an instance with DirectX 12 alone, which does
/// not load Vulkan's driver.
fn real_dx12() -> bool {
    use std::future::Future;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::DX12, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let mut list = std::pin::pin!(instance.enumerate_adapters(wgpu::Backends::DX12));
    // Outside the web the list is made at once: ready at the first poll (wgpu 30).
    let std::task::Poll::Ready(adapters) = list.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) else { return false };
    let names: Vec<String> = adapters.iter().map(|a| format!("{} ({:?})", a.get_info().name, a.get_info().device_type)).collect();
    log!("graphics: DirectX 12 cards {names:?}");
    adapters.iter().any(|a| a.get_info().device_type != wgpu::DeviceType::Cpu)
}

/// Carries out the plan on the files in the configuration folder `dir` and on the settings
/// (saved by the caller): an old mark is always taken away, a new one written when Vulkan may be
/// used; the file of the broken driver there exactly when the plan says so.
pub(crate) fn apply(dir: &Path, plan: &Plan, settings: &mut Settings) {
    if plan.fell_back {
        settings.graphics = Graphics::Directx12;
    }
    if plan.mark || plan.broken {
        let _ = std::fs::create_dir_all(dir);
    }
    if plan.mark {
        let _ = std::fs::write(dir.join(MARK), format!("EyeCanSee {} starting with Vulkan\n", crate::version()));
    } else {
        let _ = std::fs::remove_file(dir.join(MARK));
    }
    if plan.broken {
        let _ = std::fs::write(dir.join(BROKEN), "No graphics card drew: DirectX 12 alone (software) until Vulkan is chosen again\n");
    } else {
        let _ = std::fs::remove_file(dir.join(BROKEN));
    }
}

/// Before the window is made: the mark checked, written or taken away, and the settings changed
/// and saved when this start goes back to DirectX 12. What to ask wgpu for (`None`: eframe's own
/// choice). Nothing outside Windows.
pub(crate) fn before_window(settings: &mut Settings) -> Option<wgpu::Backends> {
    if !cfg!(windows) {
        return None;
    }
    let path = crate::settings::config_path(MARK)?;
    let dir = path.parent()?;
    let broken_before = dir.join(BROKEN).exists();
    let plan = plan(true, settings.graphics, wgpu::Backends::from_env(), path.exists(), broken_before, real_dx12);
    apply(dir, &plan, settings);
    if plan.fell_back {
        settings.save();
    }
    log!("graphics: {:?}, asked {:?}, mark {}, back to DirectX 12 {}, driver broken {}", settings.graphics, plan.backends, plan.mark, plan.fell_back, plan.broken);
    MARKED.store(plan.mark, Ordering::Relaxed);
    FELL_BACK.store(plan.fell_back, Ordering::Relaxed);
    BROKEN_NOW.store(plan.broken, Ordering::Relaxed);
    BROKEN_BEFORE.store(broken_before, Ordering::Relaxed);
    plan.backends
}

/// What the user is told at this start in place of the tip of the day, as Fluent ids of the title
/// and the text (`App::new`): the broken driver, at the start that finds it, before the fall
/// back to DirectX 12, which a broken driver also is. The starts after say nothing: they draw
/// with the processor all the same (Help > About says so), and keep the first-start window and
/// the tip of the day (audit A.2).
pub(crate) fn notice() -> Option<(&'static str, &'static str)> {
    notice_for(BROKEN_NOW.load(Ordering::Relaxed), BROKEN_BEFORE.load(Ordering::Relaxed), FELL_BACK.load(Ordering::Relaxed))
}

fn notice_for(broken: bool, broken_before: bool, fell_back: bool) -> Option<(&'static str, &'static str)> {
    if broken && broken_before {
        None
    } else if broken {
        Some(("graphics-broken-title", "graphics-broken-text"))
    } else if fell_back {
        Some(("vulkan-failed-title", "vulkan-failed-text"))
    } else {
        None
    }
}

/// The window could not be made at all (`eframe::run_native` gave an error, which would otherwise
/// close the program without a word): on Windows a message of the system says to update the
/// graphics card's driver, on Linux where the guide says what to try, with the error under it.
/// `language`: the one in the Options.
/// Not after a frame drawn: the window was there, and what went away is the screen (the desktop's
/// session ended); then only the log says so.
pub(crate) fn no_window(language: Option<&str>, error: &eframe::Error) {
    if had_window(&DREW, error) {
        return;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let i18n = crate::i18n::I18n::detect(language);
        let text = format!("{}\n\n{error}", i18n.t(no_window_id(true)));
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (text, title) = (wide(&text), wide("EyeCanSee"));
        // SAFETY: two strings ending with a zero, alive for the call; no owner window.
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
    }
    // Linux: the desktop's own message window (`shown_by`). Before, the program closed without a
    // word (#319).
    #[cfg(not(windows))]
    {
        let i18n = crate::i18n::I18n::detect(language);
        let text = format!("{}\n\n{error}", i18n.t(no_window_id(false)));
        eprintln!("EyeCanSee: {text}");
        let way = shown_by(&text, show);
        log!("graphics: no window told by {way:?}");
    }
}

/// Whether the window had drawn (`drew`) before `error`, told in the log.
fn had_window(drew: &AtomicBool, error: &eframe::Error) -> bool {
    let had = drew.load(Ordering::Relaxed);
    log!("graphics: {}: {error}", if had { "the window was open, closed by an error" } else { "no window" });
    had
}

/// `drew` set once `ctx` has completed a frame.
fn note_drawn(ctx: &egui::Context, drew: &AtomicBool) {
    if ctx.cumulative_frame_nr() > 0 {
        drew.store(true, Ordering::Relaxed);
    }
}

/// How `no_window` tells it on Linux.
#[cfg(not(windows))]
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// GNOME's message window.
    Zenity,
    /// KDE's.
    Kdialog,
    /// A notification of the desktop, through its portal.
    Portal,
}

/// The first way that shows `text`, tried in turn with `show`; none: only the terminal.
#[cfg(not(windows))]
fn shown_by(text: &str, show: impl Fn(Way, &str) -> bool) -> Option<Way> {
    [Way::Zenity, Way::Kdialog, Way::Portal].into_iter().find(|&way| show(way, text))
}

/// `text` shown the `way` given; false if it could not be.
#[cfg(not(windows))]
fn show(way: Way, text: &str) -> bool {
    let run = |cmd: &str, args: &[&str]| std::process::Command::new(cmd).args(args).status().is_ok_and(|s| s.success());
    match way {
        Way::Zenity => run("zenity", &["--error", "--title=EyeCanSee", "--no-markup", &format!("--text={text}")]),
        Way::Kdialog => run("kdialog", &["--title", "EyeCanSee", "--error", text]),
        Way::Portal => notified(text),
    }
}

/// `text` as a notification of the desktop, through its portal (`org.freedesktop.portal.Notification`,
/// there also in the Flatpak, which has neither zenity nor kdialog). At most 5 s waited for.
#[cfg(target_os = "linux")]
fn notified(text: &str) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let text = text.to_owned();
    crate::logging::spawn_named("no-window-notice", move || {
        let sent = tokio::runtime::Builder::new_current_thread().build().map_err(|e| e.to_string()).and_then(|rt| rt.block_on(notify(&text)).map_err(|e| e.to_string()));
        let _ = tx.send(sent);
    });
    match rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(())) => true,
        Ok(Err(e)) => {
            log!("graphics: no notification: {e}");
            false
        }
        Err(_) => {
            log!("graphics: no notification in time");
            false
        }
    }
}

#[cfg(target_os = "linux")]
async fn notify(text: &str) -> zbus::Result<()> {
    use zbus::Variant;
    let conn = zbus::Connection::session().await?;
    let portal = zbus::Proxy::new(&conn, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Notification").await?;
    let notice = std::collections::HashMap::from([("title", Variant::from("EyeCanSee")), ("body", Variant::from(text)), ("priority", Variant::from("urgent"))]);
    portal.call_method("AddNotification", &("no-window", notice)).await?;
    Ok(())
}

/// The text of `no_window` on Windows (`windows`) or on Linux. On Linux the driver is not always
/// the cause (the OpenGL of NVIDIA's own driver, #321; a session with no screen) and drivers come
/// from the distribution, not from the maker's website: a text of its own (audit A.5).
fn no_window_id(windows: bool) -> &'static str {
    if windows { "graphics-no-window" } else { "graphics-no-window-linux" }
}

/// At every pass, also with the window hidden (`App::logic`): the mark goes away once the first
/// frame has been drawn and shown (`frames` counts the frames completed: eframe paints each one
/// right after `App::ui`), or `HIDDEN` after the first pass with no frame (a window hidden from
/// the start). Until then a repaint is asked, so it does not wait for the mouse.
pub(crate) fn frame_drawn(ctx: &egui::Context) {
    note_drawn(ctx, &DREW);
    if !MARKED.load(Ordering::Relaxed) {
        return;
    }
    let Some(path) = crate::settings::config_path(MARK) else { return };
    let alive = STARTED.get_or_init(std::time::Instant::now).elapsed();
    if let Some(line) = take_after_first(&path, ctx.cumulative_frame_nr(), alive) {
        MARKED.store(false, Ordering::Relaxed);
        log!("{line}");
    } else {
        // Not at every pass with the window hidden, where no frame comes to slow it down.
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
}

/// The mark at `path` taken away once `frames` (completed) is at least one, or the start has
/// been `alive` for `HIDDEN`; true when done.
fn take_after_first(path: &Path, frames: u64, alive: std::time::Duration) -> Option<String> {
    if frames == 0 && alive < HIDDEN {
        return None;
    }
    let gone = match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => format!("not taken away: {e}"),
        _ => "taken away".into(),
    };
    Some(format!("graphics: first frame drawn or {alive:?} alive, mark {gone}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DX12: Option<wgpu::Backends> = Some(wgpu::Backends::DX12);

    /// An empty configuration folder of its own.
    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-gpu-start-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("eyecansee")
    }

    fn clean(dir: &Path) {
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The plan for the files in `dir` as they are.
    fn plan_in(dir: &Path, graphics: Graphics, real_dx12: impl FnOnce() -> bool) -> Plan {
        plan(true, graphics, None, dir.join(MARK).exists(), dir.join(BROKEN).exists(), real_dx12)
    }

    /// The question about the cards, when it must not be asked.
    fn unasked() -> bool {
        panic!("the DirectX 12 cards asked for nothing")
    }

    const fn p(backends: Option<wgpu::Backends>, mark: bool, fell_back: bool, broken: bool) -> Plan {
        Plan { backends, mark, fell_back, broken }
    }

    #[test]
    fn only_on_windows() {
        for g in [Graphics::Directx12, Graphics::Vulkan] {
            for m in [false, true] {
                assert_eq!(plan(false, g, None, m, m, unasked), Plan::default());
            }
        }
    }

    #[test]
    fn mark_written_with_vulkan() {
        let dir = temp("written");
        let mut s = Settings { graphics: Graphics::Vulkan, ..Settings::default() };
        let plan = plan_in(&dir, s.graphics, unasked);
        assert_eq!(plan, p(None, true, false, false), "every kind, Vulkan first");
        apply(&dir, &plan, &mut s);
        assert!(dir.join(MARK).exists(), "the mark before the window");
        assert_eq!(s.graphics, Graphics::Vulkan);
        clean(&dir);
    }

    /// DirectX 12 with a card that draws with it: DirectX 12 alone, Vulkan's driver not loaded.
    #[test]
    fn directx12_alone_and_no_mark() {
        let dir = temp("dx12");
        let mut s = Settings::default();
        let plan = plan_in(&dir, s.graphics, || true);
        assert_eq!(plan, p(DX12, false, false, false));
        apply(&dir, &plan, &mut s);
        assert!(!dir.join(MARK).exists());
        assert!(!dir.join(BROKEN).exists());
        assert_eq!(s.graphics, Graphics::Directx12);
    }

    /// No card draws with DirectX 12 (the software one alone, or none): every kind, as up to
    /// 0.77.0, and the mark, since Vulkan may be used.
    #[test]
    fn directx12_without_a_card_asks_every_kind() {
        assert_eq!(plan(true, Graphics::Directx12, None, false, false, || false), p(None, true, false, false));
    }

    /// Vulkan chosen, it never drew, and a card draws with DirectX 12: back to it, said once.
    #[test]
    fn mark_found_goes_back_to_directx12() {
        let dir = temp("found");
        let mut s = Settings { graphics: Graphics::Vulkan, ..Settings::default() };
        apply(&dir, &plan_in(&dir, s.graphics, unasked), &mut s);
        // The start with Vulkan ended before its first frame: the mark is still there.
        let plan = plan_in(&dir, s.graphics, || true);
        assert_eq!(plan, p(DX12, false, true, false));
        apply(&dir, &plan, &mut s);
        assert_eq!(s.graphics, Graphics::Directx12, "DirectX 12 back in the Options");
        assert!(!dir.join(MARK).exists(), "the old mark taken away");
        assert!(!dir.join(BROKEN).exists());
        // The start after: DirectX 12, nothing to say.
        assert_eq!(plan_in(&dir, s.graphics, || true), p(DX12, false, false, false));
        clean(&dir);
    }

    /// DirectX 12 in the Options and the mark there, with a card that draws with DirectX 12
    /// (chosen by hand after a start with Vulkan that never drew): DirectX 12 alone, nothing said.
    #[test]
    fn mark_found_with_directx12_chosen() {
        let dir = temp("chosen");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(MARK), "x").unwrap();
        let mut s = Settings::default();
        let plan = plan_in(&dir, s.graphics, || true);
        assert_eq!(plan, p(DX12, false, false, false));
        apply(&dir, &plan, &mut s);
        assert!(!dir.join(MARK).exists());
        assert!(!dir.join(BROKEN).exists());
        clean(&dir);
    }

    /// No card draws with DirectX 12 and Vulkan never drew, whatever the Options said: the driver
    /// does not work. Every start after draws with DirectX 12 alone (the software renderer), the
    /// first one says so, and none goes back to Vulkan by itself: no crash, window, crash, window.
    #[test]
    fn no_card_that_works_stays_on_the_software_renderer() {
        for chosen in [Graphics::Vulkan, Graphics::Directx12] {
            let dir = temp("broken");
            let mut s = Settings { graphics: chosen, ..Settings::default() };
            let first = plan_in(&dir, s.graphics, || false);
            assert!(first.mark, "Vulkan may be used: {first:?}");
            apply(&dir, &first, &mut s);
            // Vulkan closed the program: the mark is still there.
            let plan = plan_in(&dir, s.graphics, || false);
            assert_eq!(plan, p(DX12, false, chosen == Graphics::Vulkan, true));
            apply(&dir, &plan, &mut s);
            assert_eq!(s.graphics, Graphics::Directx12);
            assert!(!dir.join(MARK).exists());
            assert!(dir.join(BROKEN).exists(), "remembered");
            assert_eq!(notice_for(plan.broken, false, plan.fell_back), Some(("graphics-broken-title", "graphics-broken-text")));
            // The starts after: the same, with no mark, so Vulkan is never loaded again.
            for _ in 0..3 {
                let again = plan_in(&dir, s.graphics, || false);
                assert_eq!(again, p(DX12, false, false, true));
                apply(&dir, &again, &mut s);
                assert_eq!(notice_for(again.broken, true, again.fell_back), None, "said once, at the start that found it (audit A.2)");
            }
            clean(&dir);
        }
    }

    /// Vulkan chosen in the Options while the driver does not work: the card tried again.
    #[test]
    fn vulkan_chosen_tries_the_card_again() {
        let dir = temp("retry");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(BROKEN), "x").unwrap();
        let mut s = Settings { graphics: Graphics::Vulkan, ..Settings::default() };
        let plan = plan_in(&dir, s.graphics, unasked);
        assert_eq!(plan, p(None, true, false, false));
        apply(&dir, &plan, &mut s);
        assert!(!dir.join(BROKEN).exists());
        assert!(dir.join(MARK).exists());
        // It closed the program again: back to the software renderer, not to an alternation.
        assert_eq!(plan_in(&dir, s.graphics, || false), p(DX12, false, true, true));
        clean(&dir);
    }

    /// A card that draws with DirectX 12 appears (after a driver update): the state ends by itself.
    #[test]
    fn a_card_for_directx12_ends_it() {
        let dir = temp("updated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(BROKEN), "x").unwrap();
        let mut s = Settings::default();
        let plan = plan_in(&dir, s.graphics, || true);
        assert_eq!(plan, p(DX12, false, false, false));
        apply(&dir, &plan, &mut s);
        assert!(!dir.join(BROKEN).exists());
        assert_eq!(notice_for(plan.broken, true, plan.fell_back), None, "the tip of the day again");
        clean(&dir);
    }

    /// Audit A.2: the broken driver is said at the start that finds it; the starts after keep the
    /// first-start window and the tip of the day. Its text holds at any start, whoever ended the
    /// one with Vulkan.
    #[test]
    fn broken_driver_said_at_the_start_that_finds_it() {
        assert_eq!(notice_for(true, false, false), Some(("graphics-broken-title", "graphics-broken-text")));
        assert_eq!(notice_for(true, true, false), None, "found at an earlier start");
        for (lang, ftl) in [("en", include_str!("../locales/en.ftl")), ("it", include_str!("../locales/it.ftl"))] {
            let text = ftl.lines().find_map(|l| l.strip_prefix("graphics-broken-text = ")).unwrap();
            assert!(!text.contains("At the last start") && !text.contains("All'ultimo avvio"), "{lang}: {text}");
        }
    }

    /// Audit A.2: a window hidden from the start (minimised) draws no frame: the mark goes away
    /// after a while of life all the same, or the next start would take the driver for broken.
    #[test]
    fn mark_taken_away_after_a_while_hidden() {
        let dir = temp("hidden");
        let path = dir.join(MARK);
        let mut s = Settings { graphics: Graphics::Vulkan, ..Settings::default() };
        apply(&dir, &plan_in(&dir, s.graphics, unasked), &mut s);
        assert!(take_after_first(&path, 0, std::time::Duration::from_secs(1)).is_none(), "not at once");
        assert!(take_after_first(&path, 0, std::time::Duration::from_secs(30)).is_some(), "after a while");
        assert!(!path.exists());
        clean(&dir);
    }

    /// Audit A.5: on Linux the window that cannot be opened is not always the driver's fault (the
    /// OpenGL of NVIDIA's own driver, #321; a session with no screen), and drivers are not updated
    /// from the maker's website there: a text of its own, which points to the guide.
    /// Audit 6/12 A.3 (A.5 of 27/11, its Flatpak half): with neither zenity nor kdialog, as in the
    /// Flatpak, a window that could not be made closed the program without a word outside a
    /// terminal; the desktop's notification comes last.
    #[cfg(not(windows))]
    #[test]
    fn no_window_told_without_zenity_and_kdialog() {
        assert_eq!(shown_by("x", |_, _| true), Some(Way::Zenity));
        assert_eq!(shown_by("x", |way, _| way == Way::Kdialog), Some(Way::Kdialog));
        assert_eq!(shown_by("x", |way, _| way == Way::Portal), Some(Way::Portal));
        assert_eq!(shown_by("x", |_, _| false), None);
    }

    /// The desktop's session ended with the window open: eframe gives an error then too, and the
    /// message said that the window could not be opened with this graphics card (25/12). Said only
    /// while no frame has been drawn.
    #[test]
    fn a_window_that_was_open_is_not_said_missing() {
        let error = eframe::Error::AppCreation("made up".into());
        let (ctx, drew) = (egui::Context::default(), AtomicBool::new(false));
        note_drawn(&ctx, &drew);
        assert!(!had_window(&drew, &error), "never drawn: said");
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        note_drawn(&ctx, &drew);
        assert!(had_window(&drew, &error), "drawn: not said");
    }

    #[test]
    fn no_window_on_linux_says_what_is_true() {
        assert_eq!(no_window_id(true), "graphics-no-window");
        let id = no_window_id(false);
        assert_ne!(id, "graphics-no-window");
        for (lang, ftl, maker) in [("en", include_str!("../locales/en.ftl"), "maker"), ("it", include_str!("../locales/it.ftl"), "produttore")] {
            let start = format!("{id} = ");
            let mut lines = ftl.lines().skip_while(|l| !l.starts_with(&start));
            let first = lines.next().unwrap_or_else(|| panic!("{lang}: no {id}"));
            let text: Vec<&str> = std::iter::once(first).chain(lines.take_while(|l| l.starts_with(' '))).collect();
            let text = text.join("\n");
            assert!(!text.contains(maker) && text.contains(&format!("docs/help/{lang}/limits.md")), "{lang}: {text}");
        }
    }

    #[test]
    fn notices() {
        assert_eq!(notice_for(false, false, false), None);
        assert_eq!(notice_for(false, false, true), Some(("vulkan-failed-title", "vulkan-failed-text")));
        assert_eq!(notice_for(true, false, true), Some(("graphics-broken-title", "graphics-broken-text")));
    }

    /// The cards are asked about once at most, also when two answers need them.
    #[test]
    fn cards_asked_once() {
        let mut asked = 0;
        let plan = plan(true, Graphics::Directx12, None, false, true, || {
            asked += 1;
            true
        });
        assert_eq!(plan, p(DX12, false, false, false));
        assert_eq!(asked, 1);
    }

    /// `WGPU_BACKEND` wins: eframe asks for what it says, the mark follows it, and the state of
    /// the driver stays as it is.
    #[test]
    fn wgpu_backend_wins() {
        assert_eq!(plan(true, Graphics::Vulkan, DX12, false, false, unasked), Plan::default());
        assert_eq!(plan(true, Graphics::Directx12, Some(wgpu::Backends::VULKAN), false, false, unasked), p(None, true, false, false));
        assert_eq!(plan(true, Graphics::Vulkan, DX12, true, false, unasked), p(None, false, true, false));
        assert_eq!(plan(true, Graphics::Directx12, DX12, false, true, unasked), p(None, false, false, true));
    }

    /// The log says that the mark is still there, with why: "taken away" was written whatever
    /// had happened. A folder is not removed as a file, on any system.
    #[test]
    fn the_log_tells_a_mark_that_stayed() {
        let dir = temp("stayed");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(MARK);
        let alive = std::time::Duration::ZERO;
        std::fs::write(&path, b"").unwrap();
        let gone = take_after_first(&path, 1, alive);
        // Already gone: not a failure.
        let twice = take_after_first(&path, 1, alive);
        std::fs::create_dir(&path).unwrap();
        let why = std::fs::remove_file(&path).unwrap_err();
        let stayed = take_after_first(&path, 1, alive);
        clean(&dir);
        let start = format!("graphics: first frame drawn or {alive:?} alive, mark");
        assert_eq!(gone, Some(format!("{start} taken away")));
        assert_eq!(twice, gone);
        assert_eq!(stayed, Some(format!("{start} not taken away: {why}")));
    }

    #[test]
    fn mark_taken_away_after_first_frame() {
        let dir = temp("frame");
        let path = dir.join(MARK);
        let mut s = Settings { graphics: Graphics::Vulkan, ..Settings::default() };
        apply(&dir, &plan_in(&dir, s.graphics, unasked), &mut s);
        assert!(take_after_first(&path, 0, std::time::Duration::ZERO).is_none(), "not before a frame is drawn");
        assert!(path.exists());
        assert!(take_after_first(&path, 1, std::time::Duration::ZERO).is_some());
        assert!(!path.exists());
        // The next start with Vulkan: no fall back.
        assert_eq!(plan_in(&dir, s.graphics, unasked), p(None, true, false, false));
        clean(&dir);
    }
}
