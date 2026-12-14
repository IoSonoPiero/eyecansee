//! The first-start window (#212): which pages it shows at this start, and what closing it
//! remembers. Everyone sees the welcome page and the add-ons once, on Windows with the desktop
//! icon page between them (#210) and the default app last (#325); a later version brings the
//! window back, with the add-ons page alone, only for a new add-on that has something to offer.
//! An add-on may bring a choice of its own (`Page::addon`): the same page for who starts the
//! first time and for who updates (Piero, 12/12). In a copy that is counted the last page asks, once,
//! whether to count it (#443, `first_start_count.rs`). The window itself is in `first_start_ui.rs`,
//! the desktop icon page in `first_start_desktop.rs`, the default app in `first_start_default.rs`.

use crate::settings::Settings;

/// A page of the window, in the order shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Page {
    /// Logo, language, colors.
    Welcome,
    /// The desktop icon question of Windows (#210): only after the welcome page, and only where
    /// it is asked (`desktop_icon::ask_at_start`).
    Desktop,
    Addons,
    /// EyeCanSee as the default app (Windows, #325): the last one (Piero, 12/12), only in a copy
    /// Windows knows (`default_app::ask_at_start`).
    Default,
    /// EyeCanSee as the app that opens PDF documents (#396), the choice that goes with the PDF
    /// engine: a box on Linux (`pdf_default::ask_at_start`); on Windows the page of `Default`,
    /// where that one is not shown already.
    PdfDefault,
    /// Whether this copy is counted among those in use (#443): after every other page, only in a
    /// copy that is counted (`copy_count::offered`) and not asked yet (`first_start_count.rs`).
    Count,
}

impl Page {
    /// The add-on (`Component::kind`) whose choice the page is: it is shown only with that add-on
    /// ticked or here (`visible`), whether EyeCanSee starts the first time or was updated.
    pub(crate) fn addon(self) -> Option<&'static str> {
        (self == Page::PdfDefault).then_some("pdf-engine")
    }
}

/// The pages of `plan` shown now, `coming` telling the add-ons ticked or here: ticking one whose
/// choice has a page adds it at once, "1 of 2" included; unticking takes it away.
pub(crate) fn visible(plan: &Plan, coming: impl Fn(&str) -> bool) -> Vec<Page> {
    plan.pages.iter().copied().filter(|p| p.addon().is_none_or(&coming)).collect()
}

/// What this start shows: the pages, and the add-ons (`Component::kind`) of the add-ons page;
/// `updates`: the keys (`Updates`) of those shown because the one downloaded is older.
#[derive(PartialEq, Eq, Debug)]
pub(crate) struct Plan {
    pub(crate) pages: Vec<Page>,
    pub(crate) addons: Vec<&'static str>,
    pub(crate) updates: Vec<String>,
}

/// The add-ons of this system as the rule sees them: the kind, and whether it has something to
/// offer here (neither downloaded nor on the system: `component::Have::Missing` or `Older`).
pub(crate) type Offers<'a> = &'a [(&'static str, bool)];

/// The add-ons with an older version downloaded than the one this EyeCanSee wants: the kind, and
/// the key remembered once the update is offered (`<kind>-<version>`, the version wanted), so
/// Skip asks no more for that version, and the next one asks again (Piero, 29/11).
pub(crate) type Updates<'a> = &'a [(&'static str, String)];

/// The pages to show at this start; `None`: no window. Started with an address (a double click on
/// a picture) it waits for the next normal start. A start that shows it shows no tip of the day:
/// today counts as the tip's day, the tip comes tomorrow (as #210 decided for its question).
/// With nothing to show, a new add-on that offers nothing here (already downloaded or on the
/// system) is remembered as offered at once: it never brings the window back (Piero, 21/11).
/// `asked`: whether a page that depends on this computer is asked (`Desktop`, `Default`,
/// `PdfDefault`): it reads the desktop, the registry, the system's lists, so only for a page that
/// may be shown: the first two on the first start alone (Piero, 22/11: a page of its own for the
/// desktop icon), the third with its add-on new here, not for a newer version of one already used.
/// An add-on offered already comes back once for each newer version it has (`updates`), when the
/// downloaded one is older and in use (`Offers` true: not stood in for by the system's).
pub(crate) fn at_start(s: &mut Settings, (addons, updates): (Offers, Updates), asked: impl Fn(Page) -> bool, opened_with_address: bool, today: u64) -> Option<Plan> {
    if opened_with_address {
        return None;
    }
    let update = |kind: &str| updates.iter().find(|u| u.0 == kind).filter(|u| !offered(s, &u.1)).map(|u| u.1.clone());
    let chosen_with = |new: &[&str]| Some(Page::PdfDefault).filter(|p| p.addon().is_some_and(|k| new.contains(&k)) && asked(*p));
    let plan = if s.welcome_seen {
        let new: Vec<_> = addons.iter().filter(|(kind, offers)| *offers && (!offered(s, kind) || update(kind).is_some())).map(|a| a.0).collect();
        let first_time: Vec<_> = new.iter().copied().filter(|kind| update(kind).is_none()).collect();
        let updates = new.iter().filter_map(|kind| update(kind)).collect();
        (!new.is_empty()).then(|| Plan { pages: std::iter::once(Page::Addons).chain(chosen_with(&first_time)).collect(), addons: new, updates })
    } else {
        let all: Vec<_> = addons.iter().map(|a| a.0).collect();
        let mut pages = vec![Page::Welcome];
        pages.extend(Some(Page::Desktop).filter(|p| asked(*p)));
        pages.push(Page::Addons);
        pages.extend(Some(Page::Default).filter(|p| asked(*p)).or_else(|| chosen_with(&all)));
        Some(Plan { pages, addons: all, updates: Vec::new() })
    };
    match &plan {
        Some(_) => s.tips_day = Some(today),
        None => remember(s, addons.iter().map(|a| a.0)),
    }
    plan
}

/// The window closed (Done, Skip or Esc, and either answer that closes of the question asked
/// when ticked cards are left behind, `answered`): the welcome is seen, and every add-on it showed
/// is offered.
pub(crate) fn closed(s: &mut Settings, plan: &Plan) {
    if plan.pages.contains(&Page::Welcome) {
        s.welcome_seen = true;
    }
    remember(s, plan.addons.iter().copied());
    remember(s, plan.updates.iter().map(String::as_str));
}

/// Where the desktop icon page is. Next waits for an answer (`waits`); Skip and Esc close the
/// window without one and make no icon, and the page does not come back (`welcome_seen`):
/// Tools > Create desktop icon stays.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Desktop {
    /// Nothing chosen yet.
    Ask,
    /// Yes made the icon, with this name.
    Made(String),
    /// Yes found an icon that starts this copy already.
    There,
    No,
    /// Yes could not make it: the system's reason, on hover and in the log.
    Failed(String),
    /// No, after Yes made the icon with this name, could not take it away: the reason, on hover.
    Kept(String, String),
}

/// A choice of the desktop icon page: Yes makes the icon at once (`create`), also after No or a
/// failure; No makes none, and after Yes takes away the icon Yes made (`remove`, that one only:
/// Piero, 22/11, to change one's mind while on the page). An icon that was there already
/// (`There`) is never touched: the answer stays.
pub(crate) fn chosen(now: Desktop, yes: bool, create: impl FnOnce() -> Result<crate::desktop_icon::Made, String>, remove: impl FnOnce(&str) -> Result<(), String>) -> Desktop {
    use crate::desktop_icon::Made;
    match (now, yes) {
        (Desktop::There, _) => Desktop::There,
        (Desktop::Made(name) | Desktop::Kept(name, _), true) => Desktop::Made(name),
        (Desktop::Made(name) | Desktop::Kept(name, _), false) => match remove(&name) {
            Ok(()) => Desktop::No,
            Err(why) => Desktop::Kept(name, why),
        },
        (_, false) => Desktop::No,
        (_, true) => match create() {
            Ok(Made::Made(name)) => Desktop::Made(name),
            Ok(Made::There) => Desktop::There,
            Err(why) => Desktop::Failed(why),
        },
    }
}

/// What a page waits for before Next: the id of the sentence the page shows when Next is pressed
/// before an answer (D9, Piero, 24/11). The desktop icon page waits for Yes or No (Piero, 22/11);
/// a Yes that failed is an answer, with its error on the page. Back, Skip and Esc never wait.
pub(crate) fn waits(page: Page, desktop: &Desktop) -> Option<&'static str> {
    (page == Page::Desktop && *desktop == Desktop::Ask).then_some("desktop-icon-choose")
}

/// Why the add-ons page shown alone (after the first start) opened (CU2): new add-ons of this
/// version, newer versions of add-ons downloaded, or both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Why {
    New,
    Update,
    Both,
}

impl Why {
    /// Its value for the `what` of the page's sentence (`first-start-addons-why`).
    pub(crate) fn what(self) -> &'static str {
        match self {
            Why::New => "new",
            Why::Update => "update",
            Why::Both => "both",
        }
    }
}

/// Why the page opened alone, from the plan of this start (not from the cards, whose updates
/// become "downloaded" once they arrive): `None` on the first start, whose page says what the
/// add-ons are. An add-on of the plan is an update when its key (`<kind>-<version>`) is among
/// `updates`.
pub(crate) fn why(plan: &Plan) -> Option<Why> {
    if plan.pages.contains(&Page::Welcome) {
        return None;
    }
    let update = |kind: &str| plan.updates.iter().any(|u| u.strip_prefix(kind).is_some_and(|v| v.starts_with('-')));
    Some(match plan.addons.iter().filter(|k| update(k)).count() {
        0 => Why::New,
        n if n == plan.addons.len() => Why::Update,
        _ => Why::Both,
    })
}

/// The text of the button that downloads the ticked cards (CU1): Update when the page offers
/// only newer versions of add-ons downloaded, Download otherwise, as in Options.
pub(crate) fn download_text(plan: &Plan) -> &'static str {
    if why(plan) == Some(Why::Update) { "addon-update" } else { "first-start-download" }
}

/// The window of who updated, when EyeCanSee was started with an address (Piero, 12/12): it waits
/// for the grid, the first time it is in front, and never covers the picture. Who always opens
/// the photos with a double click would never see the new add-ons otherwise; closed from the
/// picture, EyeCanSee shows it at a later start. The first start of all waits for a normal one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Later {
    #[default]
    No,
    /// Waiting; `away`: the grid was not in front at the frame before.
    Waiting { away: bool },
}

impl Later {
    /// At the start with an address: waits, if the welcome was seen.
    pub(crate) fn at_start(s: &Settings) -> Self {
        if s.welcome_seen { Later::Waiting { away: true } } else { Later::No }
    }

    /// At every frame, with the grid in front (`grid`) and nothing over it nor a copy under way
    /// (`free`): true when the window is due now, once. The grid reached while something is in
    /// the way: at the next time it is reached.
    pub(crate) fn due(&mut self, grid: bool, free: bool) -> bool {
        let Later::Waiting { away } = *self else { return false };
        let due = grid && away && free;
        *self = if due { Later::No } else { Later::Waiting { away: !grid } };
        due
    }
}

/// What waits in the app (`App::first_start_after`).
#[derive(Default)]
pub(crate) struct Waits {
    /// Started with an address: the window of who updates waits for the grid.
    pub grid: Later,
    /// The PDFs to open with EyeCanSee once the engine under way is here.
    pub pdfs: bool,
    /// The add-ons (`Component::kind`) still downloading when the window was closed: one that
    /// fails is said in the bar (`App::first_start_failed`), its card gone with the window.
    pub downloads: Vec<&'static str>,
    /// This copy asks the question of the count (`copy_count::offered`, read at the start).
    pub count: bool,
}

/// What follows the box "Open PDF documents with EyeCanSee" ticked and confirmed with Done
/// (`pdf_default::pdf_default_waiting`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PdfChoice {
    /// The PDF engine is here: the choice is written.
    Now,
    /// Its download is under way: asked again at the next frame.
    Wait,
    /// Neither: not downloaded, failed. Nothing changes.
    Drop,
}

/// The choice counts only with the PDF engine on the disk (Piero, 12/12): without it EyeCanSee
/// would open a PDF on a button.
pub(crate) fn pdf_choice(engine_here: bool, downloading: bool) -> PdfChoice {
    match (engine_here, downloading) {
        (true, _) => PdfChoice::Now,
        (false, true) => PdfChoice::Wait,
        (false, false) => PdfChoice::Drop,
    }
}

/// How the window closed, for the tip of the day: from the last page with its Skip or Done (or
/// Download and close, once its downloads have arrived), or another way (Skip on a page before
/// the last, Esc, Close without downloading).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum How {
    Done,
    Other,
}

/// How the button that closes page `n` of `of` closes the window: Done on the last page,
/// whether it is called Skip or Done there (`close_text`, SF, Piero 6/12: Skip with nothing
/// ticked counts as Done); Other on a page before it, where it is Skip.
pub(crate) fn how(n: usize, of: usize) -> How {
    if n == of { How::Done } else { How::Other }
}

/// The text of the button that closes the add-ons page as the last one (SF, Piero 6/12, after W1): Skip until
/// Download (or Download and close) has been pressed in this window, Done after it, also while
/// it downloads, once it has arrived or failed; Done too when no card has anything to download.
/// `pressed` is remembered by the window: it is not read from the downloads, as the video and
/// CAD engines empty their place once theirs has arrived.
pub(crate) fn close_text(pressed: bool, offers: bool) -> &'static str {
    if pressed || !offers { "first-start-done" } else { "first-start-skip" }
}

/// The window closed: remembered as `closed` does, and the tip to show at once, marked as seen
/// today, so the next day brings the one after it. Only on the first start (the welcome page),
/// only closed from the last page (`How::Done`: its Skip or Done) and only with the tips on in
/// the Options (Piero, 22/11, over the decision of 21/11 that kept the first tip for the next
/// day): closed another way, the tip comes the next day from the first, as `at_start` set. With an
/// update ready to install (`update_ready`) no tip, and none marked as seen (`tips::may_open`).
pub(crate) fn closed_with_tip(s: &mut Settings, plan: &Plan, how: How, today: u64, update_ready: bool) -> Option<usize> {
    closed(s, plan);
    let due = how == How::Done && s.tips && crate::tips::may_open(update_ready) && plan.pages.contains(&Page::Welcome);
    let i = due.then(|| s.tip_next % crate::tips::TIPS.len())?;
    crate::tips::seen(s, i, today);
    Some(i)
}

/// A card of the add-ons page as the rule on closing sees it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Card {
    pub(crate) kind: &'static str,
    pub(crate) ticked: bool,
    /// Something to download here: neither downloaded nor on the system.
    pub(crate) offers: bool,
    /// Its download is under way or has arrived (one that failed has not: it can start again).
    pub(crate) started: bool,
}

/// The ticked cards left behind when the add-ons page closes: ticked, with something to download
/// and no download started. With any of them, Done, Skip and Esc ask before closing, from either page (Piero, 22/11: who
/// ticks add-ons and closes without pressing Download must be told). The button's text, Skip
/// or Done (`close_text`), does not change this.
pub(crate) fn waiting(cards: &[Card]) -> Vec<&'static str> {
    cards.iter().filter(|c| c.ticked && c.offers && !c.started).map(|c| c.kind).collect()
}

/// The answers to that question.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Answer {
    /// Download and close.
    Download,
    /// Close without downloading.
    Close,
    /// Back to the page, the ticks as they were.
    Back,
}

/// What follows an answer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum After {
    /// Back: the window stays open as it was.
    Stay,
    /// Close without downloading: closed as Done closes it.
    Closed,
    /// Download and close: the window stays open on the add-ons page, these downloads start
    /// there with their bars, and it closes by itself once they have all arrived (`ended`).
    Downloading(Vec<&'static str>),
}

/// What an answer does (Piero, 22/11, after trying the copy: Download and close does not close
/// at once and download behind the program, it downloads in the window and then closes).
pub(crate) fn answered(s: &mut Settings, plan: &Plan, waiting: Vec<&'static str>, answer: Answer) -> After {
    match answer {
        Answer::Back => After::Stay,
        Answer::Download => After::Downloading(waiting),
        Answer::Close => {
            closed(s, plan);
            After::Closed
        }
    }
}

/// Where a download started by Download and close is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Download {
    Running,
    Arrived,
    Failed,
}

/// The downloads of Download and close: `Some(true)` all arrived, the window closes by itself;
/// `Some(false)` one failed, the window stays open with its error and closes with Done, as after
/// Download; `None` still under way.
pub(crate) fn ended(downloads: &[Download]) -> Option<bool> {
    if downloads.contains(&Download::Failed) {
        Some(false)
    } else if downloads.contains(&Download::Running) {
        None
    } else {
        Some(true)
    }
}

/// The add-ons whose place `at_start` needs, out of `kinds`: for each, `component::have` reads
/// the disk and asks the system's copy (for FFmpeg, `ffmpeg -decoders`), before the window
/// (audit C.4). None with an address (no window), all on the first start (the window shows them
/// all), then only those not offered yet, or with an update not offered yet (`updates`, read
/// from the disk alone): the others `at_start` would not show anyway.
pub(crate) fn to_read(s: &Settings, kinds: &[&'static str], updates: Updates, opened_with_address: bool) -> Vec<&'static str> {
    match (opened_with_address, s.welcome_seen) {
        (true, _) => Vec::new(),
        (false, false) => kinds.to_vec(),
        (false, true) => kinds.iter().copied().filter(|k| !offered(s, k) || updates.iter().any(|u| u.0 == *k && !offered(s, &u.1))).collect(),
    }
}

fn offered(s: &Settings, kind: &str) -> bool {
    s.addons_offered.iter().any(|k| k == kind)
}

fn remember<'a>(s: &mut Settings, kinds: impl Iterator<Item = &'a str>) {
    for kind in kinds {
        if !offered(s, kind) {
            s.addons_offered.push(kind.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 20_000;
    const ALL: Offers = &[("libmpv", true), ("ffmpeg", false), ("occt", true)];

    fn both(addons: &[&'static str]) -> Option<Plan> {
        Some(Plan { pages: vec![Page::Welcome, Page::Addons], addons: addons.to_vec(), updates: Vec::new() })
    }

    /// `super::at_start` where the desktop icon is not asked (Linux, the installer's copy, an
    /// icon already there).
    fn at_start(s: &mut Settings, addons: Offers, opened_with_address: bool, today: u64) -> Option<Plan> {
        super::at_start(s, (addons, &[]), |_| false, opened_with_address, today)
    }

    /// Windows, the first start: four pages, the desktop icon after the welcome and the default app
    /// (#325) last, after the add-ons (Piero, 12/12). Closing remembers as with two: no setting of their own, the
    /// pages do not come back.
    #[test]
    fn first_start_on_windows_four_pages() {
        let mut s = Settings::default();
        let plan = super::at_start(&mut s, (ALL, &[]), |_| true, false, DAY).unwrap();
        assert_eq!(plan.pages, [Page::Welcome, Page::Desktop, Page::Addons, Page::Default]);
        assert_eq!(plan.addons, ["libmpv", "ffmpeg", "occt"]);
        assert_eq!(s.tips_day, Some(DAY), "the tip waits for tomorrow");
        let before = s.clone();
        closed(&mut s, &plan);
        assert_eq!(s, Settings { welcome_seen: true, addons_offered: vec!["libmpv".into(), "ffmpeg".into(), "occt".into()], ..before });
        assert_eq!(super::at_start(&mut s, (ALL, &[]), |_| true, false, DAY + 1), None);
    }

    /// The desktop icon page never comes alone or with a new add-on, and never with an address:
    /// on those starts the desktop is not even read.
    #[test]
    fn desktop_page_only_after_the_welcome() {
        let never = |_: Page| -> bool { panic!("the desktop and the registry are read only on the first start") };
        let mut s = Settings { welcome_seen: true, addons_offered: vec!["libmpv".into(), "ffmpeg".into(), "occt".into()], ..Settings::default() };
        let with_pdf: Offers = &[("libmpv", true), ("ffmpeg", false), ("occt", true), ("pdf", true)];
        assert_eq!(super::at_start(&mut s, (with_pdf, &[]), never, false, DAY), Some(Plan { pages: vec![Page::Addons], addons: vec!["pdf"], updates: Vec::new() }));
        assert_eq!(super::at_start(&mut s, (ALL, &[]), never, false, DAY), None, "nothing new");
        assert_eq!(super::at_start(&mut Settings::default(), (ALL, &[]), never, true, DAY), None, "started with an address");
    }

    /// Next waits only on the desktop icon page, and only until Yes or No is chosen; whatever Yes
    /// did, the failure too, is an answer.
    #[test]
    fn next_waits_for_the_desktop_answer() {
        assert_eq!(waits(Page::Desktop, &Desktop::Ask), Some("desktop-icon-choose"));
        assert_eq!(waits(Page::Default, &Desktop::Ask), None, "the default app page never waits (#325)");
        for answered in [Desktop::No, Desktop::Made("EyeCanSee".into()), Desktop::There, Desktop::Failed("x".into())] {
            assert_eq!(waits(Page::Desktop, &answered), None, "{answered:?}");
        }
        for page in [Page::Welcome, Page::Addons] {
            assert_eq!(waits(page, &Desktop::Ask), None, "{page:?}");
        }
    }

    /// Yes makes the icon at once and says what happened; No makes none; after No or a failure
    /// Yes still makes it; No after Yes takes away the icon Yes made, and only that one; an icon
    /// that was there already stays whatever is answered.
    #[test]
    fn desktop_answers() {
        use crate::desktop_icon::Made;
        let made = || Ok(Made::Made("EyeCanSee (2)".into()));
        let never = || -> Result<Made, String> { panic!("nothing to make") };
        let keep = |_: &str| -> Result<(), String> { panic!("nothing to take away") };
        let chosen = |now, yes, create: &dyn Fn() -> Result<Made, String>| chosen(now, yes, create, keep);
        assert_eq!(chosen(Desktop::Ask, true, &made), Desktop::Made("EyeCanSee (2)".into()));
        assert_eq!(chosen(Desktop::Ask, true, &|| Ok(Made::There)), Desktop::There);
        assert_eq!(chosen(Desktop::Ask, true, &|| Err("access denied".into())), Desktop::Failed("access denied".into()));
        assert_eq!(chosen(Desktop::Ask, false, &never), Desktop::No);
        assert_eq!(chosen(Desktop::No, true, &made), Desktop::Made("EyeCanSee (2)".into()));
        assert_eq!(chosen(Desktop::No, false, &never), Desktop::No);
        assert_eq!(chosen(Desktop::Failed("x".into()), true, &made), Desktop::Made("EyeCanSee (2)".into()), "Yes again tries again");
        assert_eq!(chosen(Desktop::Failed("x".into()), false, &never), Desktop::No);
        assert_eq!(chosen(Desktop::There, false, &never), Desktop::There, "an icon there before is never taken away");
        assert_eq!(chosen(Desktop::There, true, &never), Desktop::There);
        assert_eq!(chosen(Desktop::Made("EyeCanSee".into()), true, &never), Desktop::Made("EyeCanSee".into()), "Yes makes no second one");
    }

    /// No after Yes takes away the icon Yes made, by its name; when that fails the icon stays and
    /// the page says so; Yes then keeps it, No tries again.
    #[test]
    fn no_after_yes_takes_the_icon_away() {
        use crate::desktop_icon::Made;
        let never = || -> Result<Made, String> { panic!("nothing to make") };
        let gone = std::cell::RefCell::new(Vec::new());
        let removed = |name: &str| -> Result<(), String> { gone.borrow_mut().push(name.to_string()); Ok(()) };
        assert_eq!(chosen(Desktop::Made("EyeCanSee (2)".into()), false, never, removed), Desktop::No);
        assert_eq!(*gone.borrow(), ["EyeCanSee (2)"], "that icon, by its name");
        let stuck = Desktop::Kept("EyeCanSee".into(), "in use".into());
        assert_eq!(chosen(Desktop::Made("EyeCanSee".into()), false, never, |_| Err("in use".into())), stuck);
        assert_eq!(chosen(stuck.clone(), true, never, |_| unreachable!()), Desktop::Made("EyeCanSee".into()));
        assert_eq!(chosen(stuck, false, never, |_| Ok(())), Desktop::No);
    }

    /// The first start: both pages, every add-on (also one already on the system, which says so),
    /// and no tip of the day.
    #[test]
    fn first_start_both_pages_every_addon() {
        let mut s = Settings::default();
        assert_eq!(at_start(&mut s, ALL, false, DAY), both(&["libmpv", "ffmpeg", "occt"]));
        assert_eq!(s.tips_day, Some(DAY), "the tip waits for tomorrow");
        assert_eq!(crate::tips::at_start(&s, DAY, false), None);
        assert_eq!(crate::tips::at_start(&s, DAY + 1, false), Some(0), "the first tip, tomorrow");
    }

    /// Closing remembers: the next start shows nothing, and the tip comes as usual.
    #[test]
    fn closed_once_then_nothing() {
        let mut s = Settings::default();
        let plan = at_start(&mut s, ALL, false, DAY).unwrap();
        closed(&mut s, &plan);
        assert!(s.welcome_seen);
        assert_eq!(s.addons_offered, ["libmpv", "ffmpeg", "occt"]);
        assert_eq!(at_start(&mut s, ALL, false, DAY + 1), None);
        assert_eq!(s.tips_day, Some(DAY), "untouched on a start without the window");
    }

    /// A later version brings a new add-on: only the add-ons page, only the new one.
    #[test]
    fn new_addon_only_its_page() {
        let mut s = Settings { welcome_seen: true, addons_offered: vec!["libmpv".into(), "ffmpeg".into(), "occt".into()], ..Settings::default() };
        let with_pdf: Offers = &[("libmpv", true), ("ffmpeg", false), ("occt", true), ("pdf", true)];
        let plan = at_start(&mut s, with_pdf, false, DAY).unwrap();
        assert_eq!(plan, Plan { pages: vec![Page::Addons], addons: vec!["pdf"], updates: Vec::new() });
        closed(&mut s, &plan);
        assert_eq!(at_start(&mut s, with_pdf, false, DAY), None);
    }

    /// A new add-on with nothing to offer here (on the system, downloaded) brings no window and is
    /// offered at once: it does not come back when the system loses its copy (Piero, 21/11).
    #[test]
    fn new_addon_already_here_no_window() {
        let mut s = Settings { welcome_seen: true, addons_offered: vec!["libmpv".into()], ..Settings::default() };
        assert_eq!(at_start(&mut s, &[("libmpv", true), ("ffmpeg", false)], false, DAY), None);
        assert_eq!(s.addons_offered, ["libmpv", "ffmpeg"]);
        assert_eq!(at_start(&mut s, &[("libmpv", true), ("ffmpeg", true)], false, DAY), None);
    }

    /// An add-on that does not exist for this system is not in the list (`component::addons`), so
    /// it never brings the window back; one offered on another system does not count here either.
    #[test]
    fn addon_of_another_system_no_window() {
        let mut s = Settings { welcome_seen: true, addons_offered: vec!["libmpv".into(), "ffmpeg".into(), "occt".into(), "other".into()], ..Settings::default() };
        assert_eq!(at_start(&mut s, ALL, false, DAY), None);
    }

    /// Who updates from a version without the window (its settings.json has neither key): both
    /// pages once.
    #[test]
    fn update_from_a_version_without_the_window() {
        let mut old: Settings = serde_json::from_str(r#"{"thumb_cache_mb": 50, "tips_day": 19999}"#).unwrap();
        assert!(!old.welcome_seen && old.addons_offered.is_empty());
        assert_eq!(at_start(&mut old, ALL, false, DAY), both(&["libmpv", "ffmpeg", "occt"]));
        let plan = both(&["libmpv", "ffmpeg", "occt"]).unwrap();
        closed(&mut old, &plan);
        let back: Settings = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert!(back.welcome_seen);
        assert_eq!(back.addons_offered, ["libmpv", "ffmpeg", "occt"]);
    }

    fn card(kind: &'static str, ticked: bool, offers: bool, started: bool) -> Card {
        Card { kind, ticked, offers, started }
    }

    /// Nothing ticked: closing asks nothing.
    #[test]
    fn no_ticks_nothing_waits() {
        assert!(waiting(&[]).is_empty());
        assert!(waiting(&[card("libmpv", false, true, false), card("ffmpeg", false, false, false), card("occt", false, true, true)]).is_empty());
    }

    /// A tick on a card whose download is under way or has arrived does not wait.
    #[test]
    fn ticks_with_the_download_started_do_not_wait() {
        assert!(waiting(&[card("libmpv", true, true, true), card("occt", true, false, true)]).is_empty());
    }

    /// A tick on an add-on already downloaded or on the system does not wait.
    #[test]
    fn ticks_on_addons_already_here_do_not_wait() {
        assert!(waiting(&[card("libmpv", true, false, false), card("ffmpeg", true, false, false)]).is_empty());
    }

    /// Ticked, something to download, no download started: these wait, and only these.
    #[test]
    fn ticks_not_downloaded_wait() {
        let cards = [card("libmpv", true, true, false), card("ffmpeg", true, false, false), card("occt", true, true, false), card("pdf", true, true, true), card("font", false, true, false)];
        assert_eq!(waiting(&cards), ["libmpv", "occt"]);
        assert_eq!(waiting(&cards[..1]), ["libmpv"]);
    }

    /// Download and close: the waiting ones start and the window stays open, nothing remembered
    /// yet; it closes by itself, as Done, once they have all arrived.
    #[test]
    fn download_and_close_starts_the_waiting_ones() {
        let mut s = Settings::default();
        let plan = at_start(&mut s, ALL, false, DAY).unwrap();
        assert_eq!(answered(&mut s, &plan, vec!["libmpv", "occt"], Answer::Download), After::Downloading(vec!["libmpv", "occt"]));
        assert!(!s.welcome_seen && s.addons_offered.is_empty(), "still open");
    }

    /// All arrived: closes by itself. One failed: stays open, whatever the others do. One under
    /// way and none failed: waits.
    #[test]
    fn closes_by_itself_only_when_all_arrived() {
        use Download::{Arrived, Failed, Running};
        assert_eq!(ended(&[Arrived, Arrived]), Some(true));
        assert_eq!(ended(&[Arrived]), Some(true));
        assert_eq!(ended(&[Arrived, Failed]), Some(false));
        assert_eq!(ended(&[Running, Failed]), Some(false), "a failure ends the wait at once");
        assert_eq!(ended(&[Arrived, Running]), None);
        assert_eq!(ended(&[Running]), None);
    }

    /// Close without downloading: nothing starts, and it counts as closing, exactly as Done.
    #[test]
    fn close_without_downloading_starts_nothing() {
        let (mut s, mut done) = (Settings::default(), Settings::default());
        let plan = at_start(&mut s, ALL, false, DAY).unwrap();
        at_start(&mut done, ALL, false, DAY);
        closed(&mut done, &plan);
        assert_eq!(answered(&mut s, &plan, vec!["libmpv", "occt"], Answer::Close), After::Closed);
        assert_eq!(s, done, "the same settings as after Done");
        assert!(s.welcome_seen);
        assert_eq!(s.addons_offered, ["libmpv", "ffmpeg", "occt"]);
    }

    /// Back: the window stays open, nothing starts and nothing is remembered; the add-ons page
    /// shown alone (a new add-on) the same, and closing it does not touch the welcome.
    #[test]
    fn back_keeps_the_window_open() {
        let mut s = Settings::default();
        let plan = at_start(&mut s, ALL, false, DAY).unwrap();
        assert_eq!(answered(&mut s, &plan, vec!["libmpv"], Answer::Back), After::Stay);
        assert!(!s.welcome_seen && s.addons_offered.is_empty());
        assert!(at_start(&mut s, ALL, false, DAY).is_some(), "not closed: it comes back");

        let mut s = Settings { addons_offered: vec!["libmpv".into()], ..Settings::default() };
        let alone = Plan { pages: vec![Page::Addons], addons: vec!["pdf"], updates: Vec::new() };
        assert_eq!(answered(&mut s, &alone, vec!["pdf"], Answer::Back), After::Stay);
        assert_eq!(s.addons_offered, ["libmpv"]);
        assert_eq!(answered(&mut s, &alone, vec!["pdf"], Answer::Close), After::Closed);
        assert_eq!(s.addons_offered, ["libmpv", "pdf"]);
        assert!(!s.welcome_seen, "the add-ons page alone does not show the welcome");
    }

    /// A start of the app at `day` with `s`: the window (closed `how`) and the tip shown, if any.
    /// With `address`, started with a file.
    fn start(s: &mut Settings, day: u64, how: How, address: bool) -> (bool, Option<usize>) {
        match at_start(s, ALL, address, day) {
            Some(plan) => (true, closed_with_tip(s, &plan, how, day, false)),
            None => (false, crate::tips::at_start(s, day, address).inspect(|&i| crate::tips::seen(s, i, day))),
        }
    }

    /// The cases of Piero's prompt of 22/11 (a-h): Done on the first start brings the first tip
    /// at once, and the next day the second; closed another way, no tip that day and the first
    /// the next day; started with a file, no window and no tip; tips off, no tip after Done.
    #[test]
    fn the_tip_after_the_window() {
        let mut s = Settings::default();
        assert_eq!(start(&mut s, DAY, How::Done, false), (true, Some(0)), "a: the window, then tip 1");
        assert!(s.welcome_seen, "saved as seen before the tip");
        assert_eq!(start(&mut s, DAY, How::Done, false), (false, None), "b: the same day, nothing");
        assert_eq!(start(&mut s, DAY + 1, How::Done, false), (false, Some(1)), "c: the next day, tip 2");

        let mut s = Settings::default();
        assert_eq!(start(&mut s, DAY, How::Other, false), (true, None), "d: Skip, Esc, Close without downloading");
        assert_eq!(start(&mut s, DAY, How::Other, false), (false, None), "e: the same day, nothing");
        assert_eq!(start(&mut s, DAY + 1, How::Other, false), (false, Some(0)), "f: the next day, tip 1");

        let mut s = Settings::default();
        assert_eq!(start(&mut s, DAY, How::Done, true), (false, None), "g: with a file, no window and no tip");
        assert!(!s.welcome_seen, "the window waits for a normal start");

        let mut s = Settings { tips: false, ..Settings::default() };
        assert_eq!(start(&mut s, DAY, How::Done, false), (true, None), "h: tips off in the Options");
    }

    /// SF (Piero, 6/12): the button that closes the add-ons page, for each case of Fable's table.
    /// Skip while Download has not been pressed and there is something to download, ticked or
    /// not; Done once it has been pressed (under way, arrived, failed: the window remembers it),
    /// and Done when there is nothing to download.
    #[test]
    fn skip_until_download_is_pressed() {
        assert_eq!(close_text(false, true), "first-start-skip", "something to download, nothing ticked or ticks not downloaded");
        assert_eq!(close_text(true, true), "first-start-done", "Download pressed: under way, or one failed");
        assert_eq!(close_text(true, false), "first-start-done", "Download pressed and all arrived");
        assert_eq!(close_text(false, false), "first-start-done", "nothing to download: all with the green mark");
    }

    /// SF (Piero, 6/12): Skip on the last page closes as Done, so on the first start the first tip
    /// comes at once; Skip on the first page, and on one in the middle (Windows), closes another
    /// way and the tips start the next day, as before.
    #[test]
    fn skip_on_the_last_page_brings_the_tip_at_once() {
        assert_eq!((how(2, 2), how(1, 1), how(4, 4)), (How::Done, How::Done, How::Done), "the last page");
        assert_eq!((how(1, 2), how(1, 4), how(2, 3), how(3, 4)), (How::Other, How::Other, How::Other, How::Other), "a page before it");
        let mut s = Settings::default();
        assert_eq!(start(&mut s, DAY, how(2, 2), false), (true, Some(0)), "Skip on the last page: the first tip now");
        let mut s = Settings::default();
        assert_eq!(start(&mut s, DAY, how(1, 2), false), (true, None), "Skip on the first page: no tip today");
        assert_eq!(start(&mut s, DAY + 1, How::Other, false), (false, Some(0)), "the first tip the next day");
        let mut s = Settings::default();
        assert_eq!(start(&mut s, DAY, how(2, 3), false), (true, None), "Skip on a page in the middle: no tip today");
    }

    /// The add-ons page alone, for a new add-on of a later version: Done brings no tip, the day
    /// goes on as before.
    #[test]
    fn no_tip_after_the_addons_page_alone() {
        let mut s = Settings { welcome_seen: true, ..Settings::default() };
        let alone = Plan { pages: vec![Page::Addons], addons: vec!["pdf"], updates: Vec::new() };
        assert_eq!(closed_with_tip(&mut s, &alone, How::Done, DAY, false), None);
    }

    /// UP1 (Piero, 7/12): Done on the first start with an update ready to install brings no tip,
    /// which would keep the clicks from its red button; none is marked as seen, so the next day
    /// brings the first one.
    #[test]
    fn no_tip_after_the_window_with_an_update_ready() {
        let mut s = Settings::default();
        let plan = at_start(&mut s, ALL, false, DAY).unwrap();
        assert_eq!(closed_with_tip(&mut s, &plan, How::Done, DAY, true), None, "a tip over the red button");
        assert!(s.welcome_seen, "the window remembered as closed");
        assert_eq!(s.tip_next, 0, "a tip not shown marked as seen");
        assert_eq!(crate::tips::at_start(&s, DAY, false), None, "no tip later the same day");
        assert_eq!(crate::tips::at_start(&s, DAY + 1, false), Some(0), "the first tip, the next day");
    }

    /// Audit C.4: reading an add-on's place costs (FFmpeg: `ffmpeg -decoders`, before the window),
    /// so a start reads only those the window may show: none with an address, all on the first
    /// start, then only those not offered yet (after the first start, none).
    #[test]
    fn only_the_add_ons_not_offered_yet_are_read() {
        let kinds = ["libmpv", "ffmpeg", "occt"];
        assert_eq!(to_read(&Settings::default(), &kinds, &[], false), kinds, "the first start shows them all");
        assert_eq!(to_read(&Settings::default(), &kinds, &[], true), Vec::<&str>::new(), "started with an address: no window");
        let seen = Settings { welcome_seen: true, addons_offered: vec!["libmpv".into(), "ffmpeg".into(), "occt".into()], ..Settings::default() };
        assert_eq!(to_read(&seen, &kinds, &[], false), Vec::<&str>::new(), "all offered already");
        let one_new = Settings { welcome_seen: true, addons_offered: vec!["libmpv".into(), "ffmpeg".into()], ..Settings::default() };
        assert_eq!(to_read(&one_new, &kinds, &[], false), ["occt"], "only the new one");
        // What `at_start` makes of the add-ons read is what it made of them all.
        let all: Offers = &[("libmpv", false), ("ffmpeg", true), ("occt", true)];
        for s in [Settings::default(), one_new.clone(), seen.clone()] {
            let read = to_read(&s, &kinds, &[], false);
            let fewer: Vec<_> = all.iter().filter(|a| read.contains(&a.0)).copied().collect();
            let (mut a, mut b) = (s.clone(), s.clone());
            assert_eq!(at_start(&mut a, all, false, DAY), at_start(&mut b, &fewer, false, DAY));
            assert_eq!(a, b);
        }
    }

    /// Piero, 29/11: a downloaded add-on older than the one this version wants brings the add-ons
    /// page back with it, once for each version: Skip asks no more for that one, the next asks.
    #[test]
    fn an_older_download_asks_once_for_each_version() {
        let seen = Settings { welcome_seen: true, addons_offered: vec!["libmpv".into(), "ffmpeg".into(), "occt".into()], ..Settings::default() };
        let mut s = seen.clone();
        let v3: Updates = &[("libmpv", "libmpv-3".into())];
        let plan = super::at_start(&mut s, (ALL, v3), |_| false, false, DAY).unwrap();
        assert_eq!(plan, Plan { pages: vec![Page::Addons], addons: vec!["libmpv"], updates: vec!["libmpv-3".into()] });
        closed(&mut s, &plan);
        assert_eq!(super::at_start(&mut s, (ALL, v3), |_| false, false, DAY + 1), None, "skipped: not again");
        let v4: Updates = &[("libmpv", "libmpv-4".into())];
        assert!(super::at_start(&mut s, (ALL, v4), |_| false, false, DAY + 2).is_some(), "the next version asks");
        // Not in use (the system's stands in for it: nothing to offer): not asked, not remembered.
        let mut t = seen.clone();
        assert_eq!(super::at_start(&mut t, (&[("libmpv", false)], v3), |_| false, false, DAY), None);
        assert!(!t.addons_offered.contains(&"libmpv-3".into()));
        // Read only when it may be shown.
        assert_eq!(to_read(&seen, &["libmpv", "ffmpeg", "occt"], v3, false), ["libmpv"]);
        assert_eq!(to_read(&s, &["libmpv", "ffmpeg", "occt"], v3, false), Vec::<&str>::new());
    }

    /// Started with an address: nothing, not even remembered; the next normal start shows it.
    #[test]
    fn started_with_an_address_waits() {
        let mut s = Settings::default();
        assert_eq!(at_start(&mut s, ALL, true, DAY), None);
        assert_eq!((s.welcome_seen, s.addons_offered.len(), s.tips_day), (false, 0, None));
        assert!(at_start(&mut s, ALL, false, DAY).is_some());
    }

    /// CU1 and CU2 (6/12): the page shown alone says why it opened and, with only updates, its
    /// button is Update; on the first start neither (the page says what the add-ons are).
    #[test]
    fn the_page_alone_says_why() {
        let plan = |pages: Vec<Page>, addons: &[&'static str], updates: &[&str]| Plan { pages, addons: addons.to_vec(), updates: updates.iter().map(|u| u.to_string()).collect() };
        let alone = |addons, updates| plan(vec![Page::Addons], addons, updates);
        let first = plan(vec![Page::Welcome, Page::Addons], &["libmpv", "ffmpeg"], &[]);
        assert_eq!((why(&first), download_text(&first)), (None, "first-start-download"));
        let new = alone(&["pdf"], &[]);
        assert_eq!((why(&new), download_text(&new)), (Some(Why::New), "first-start-download"));
        let update = alone(&["libmpv", "occt"], &["libmpv-0.42.0-3", "occt-8.0.3-1"]);
        assert_eq!((why(&update), download_text(&update)), (Some(Why::Update), "addon-update"));
        let both = alone(&["libmpv", "pdf"], &["libmpv-0.42.0-3"]);
        assert_eq!((why(&both), download_text(&both)), (Some(Why::Both), "first-start-download"));
        // A key of another add-on that starts the same does not count.
        assert_eq!(why(&alone(&["lib"], &["libmpv-1"])), Some(Why::New));
    }

    /// CU2 (6/12): the sentence of the page alone, in both languages, for each reason, with one
    /// card and with more: never the first start's ("These parts…", "The others…").
    #[test]
    fn the_sentences_of_the_page_alone() {
        let first = |lang| [crate::i18n::I18n::new(lang).t("first-start-addons-text"), crate::i18n::I18n::new(lang).t("first-start-addons-later")];
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let mut seen = std::collections::HashSet::new();
            for what in [Why::New, Why::Update, Why::Both] {
                for n in ["1", "2"] {
                    let text = i18n.t_args("first-start-addons-why", &[("what", what.what()), ("n", n)]);
                    assert!(!text.is_empty() && text != "first-start-addons-why" && !first(lang).contains(&text), "{lang} {what:?} {n}: {text}");
                    assert!(seen.insert(text.clone()) || what == Why::Both, "{lang} {what:?} {n}: the same as another: {text}");
                    // Two lines as the first start's: why, then what to tick; no indent left.
                    let lines: Vec<&str> = text.lines().collect();
                    assert!(lines.len() == 2 && lines.iter().all(|l| !l.starts_with(' ')), "{lang} {what:?} {n}: {lines:?}");
                }
            }
            let later = i18n.t("first-start-addons-alone-later");
            assert!(later != "first-start-addons-alone-later" && !first(lang).contains(&later), "{lang}");
        }
    }

    /// The settings an EyeCanSee 0.78 leaves behind (made up, its keys as it writes them): the
    /// welcome seen, its three add-ons offered.
    fn from_0_78() -> Settings {
        serde_json::from_str(r#"{"welcome_seen": true, "addons_offered": ["libmpv", "ffmpeg", "occt"], "tips_day": 19999, "tip_next": 5}"#).unwrap()
    }

    const NOW: Offers = &[("libmpv", true), ("ffmpeg", false), ("occt", true), ("magick", true), ("pdf-engine", true)];
    const PDF: fn(&str) -> bool = |k| k == "pdf-engine";

    /// Piero, 12/12: who updates sees the new add-ons, and with the PDF engine ticked (or here)
    /// the page of the choice that goes with it, as who starts the first time; unticked, the
    /// add-ons page alone as before. Closed, it does not come back at the next start.
    #[test]
    fn who_updates_gets_the_choice_of_a_new_add_on() {
        let mut s = from_0_78();
        let pdf_only = |p: Page| p == Page::PdfDefault || panic!("{p:?} asked after the first start");
        let plan = super::at_start(&mut s, (NOW, &[]), pdf_only, false, DAY).unwrap();
        assert_eq!((plan.addons.as_slice(), why(&plan)), (&["magick", "pdf-engine"][..], Some(Why::New)));
        assert_eq!(visible(&plan, |_| false), [Page::Addons], "not ticked: the window of before");
        assert_eq!(visible(&plan, |k| k == "magick"), [Page::Addons], "another add-on ticked");
        assert_eq!(visible(&plan, PDF), [Page::Addons, Page::PdfDefault]);
        closed(&mut s, &plan);
        assert_eq!(super::at_start(&mut s, (NOW, &[]), |_| true, false, DAY + 1), None, "once");
    }

    /// Not asked where the choice cannot be made or is made already (the zip copy of Windows, a
    /// build from its folder, EyeCanSee already the default): the add-ons page alone, ticked too.
    #[test]
    fn no_choice_where_it_is_not_asked() {
        let plan = super::at_start(&mut from_0_78(), (NOW, &[]), |_| false, false, DAY).unwrap();
        assert_eq!(visible(&plan, |_| true), [Page::Addons]);
        let first = super::at_start(&mut Settings::default(), (NOW, &[]), |_| false, false, DAY).unwrap();
        assert_eq!(visible(&first, |_| true), [Page::Welcome, Page::Addons]);
    }

    /// A newer version of an engine the user has brings its card and no choice: it was made when
    /// the engine was new. Nor does another new add-on.
    #[test]
    fn no_choice_with_an_update_or_another_add_on() {
        let never = |p: Page| -> bool { panic!("{p:?} asked") };
        let mut s = from_0_78();
        s.addons_offered.extend(["magick".into(), "pdf-engine".into()]);
        let v2: Updates = &[("pdf-engine", "pdf-engine-2".into())];
        let plan = super::at_start(&mut s, (NOW, v2), never, false, DAY).unwrap();
        assert_eq!((plan.pages.as_slice(), plan.addons.as_slice()), (&[Page::Addons][..], &["pdf-engine"][..]));
        let plan = super::at_start(&mut from_0_78(), (&[("magick", true)], &[]), never, false, DAY).unwrap();
        assert_eq!(plan.pages, [Page::Addons]);
    }

    /// The first start on Linux: the choice is the last page, with the engine ticked or here; on
    /// Windows the page of the default app is there whatever is ticked, and no second one.
    #[test]
    fn the_first_start_with_the_pdf_engine() {
        let linux = super::at_start(&mut Settings::default(), (NOW, &[]), |p| p == Page::PdfDefault, false, DAY).unwrap();
        assert_eq!(visible(&linux, |_| false), [Page::Welcome, Page::Addons]);
        assert_eq!(visible(&linux, PDF), [Page::Welcome, Page::Addons, Page::PdfDefault]);
        let windows = super::at_start(&mut Settings::default(), (NOW, &[]), |_| true, false, DAY).unwrap();
        for coming in [true, false] {
            assert_eq!(visible(&windows, |_| coming), [Page::Welcome, Page::Desktop, Page::Addons, Page::Default]);
        }
        // Without the PDFs in this build there is no choice to make.
        let without = super::at_start(&mut Settings::default(), (ALL, &[]), |p| p == Page::PdfDefault, false, DAY).unwrap();
        assert_eq!(without.pages, [Page::Welcome, Page::Addons]);
    }

    /// Piero, 12/12: started with an address, the window of who updates waits for the grid and
    /// comes once; with something in the way, at the next time the grid is reached. The first
    /// start of all never waits (`at_start`: the next normal start shows it).
    #[test]
    fn the_window_waits_for_the_grid() {
        assert_eq!(Later::at_start(&Settings::default()), Later::No);
        let mut l = Later::at_start(&from_0_78());
        let steps = [
            (false, true, false, "the picture"),
            (false, true, false, "the picture, later"),
            (true, false, false, "the grid, with a copy under way"),
            (true, true, false, "the copy ended: not in the middle of the work in the grid"),
            (false, true, false, "another picture"),
            (true, true, true, "the grid again"),
            (true, true, false, "once"),
            (false, true, false, "a picture"),
            (true, true, false, "never again"),
        ];
        for (grid, free, due, when) in steps {
            assert_eq!(l.due(grid, free), due, "{when}");
        }
        assert!(Later::at_start(&from_0_78()).due(true, true), "a folder: the grid is there at once");
    }

    /// The condition of Piero (12/12): EyeCanSee becomes the default only with the PDF engine
    /// here; under way it waits, not downloaded or failed nothing changes.
    #[test]
    fn the_pdf_choice_only_with_the_engine() {
        assert_eq!(pdf_choice(true, false), PdfChoice::Now);
        assert_eq!(pdf_choice(true, true), PdfChoice::Now);
        assert_eq!(pdf_choice(false, true), PdfChoice::Wait);
        assert_eq!(pdf_choice(false, false), PdfChoice::Drop);
    }
}
