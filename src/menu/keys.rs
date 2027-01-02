//! #322: the bar of the menus from the keyboard, as on Windows and in the GTK and Qt programs:
//! Alt pressed and let go alone, or F10, lights File; the arrows, Enter, Esc and the underlined
//! letters move through the menus. The logic, without egui: what a key does (`Nav::key`), when
//! Alt was pressed alone (`AltAlone`), which letter a label has and where it is underlined. The
//! keys reach it from `keys_ui`.

/// An entry of an open menu, as drawn in the last frame; separators and notes are not entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub letter: Option<char>,
    pub enabled: bool,
    /// It opens a submenu.
    pub sub: bool,
}

/// A key, as the bar reads it: Space is Enter; `Toggle` is Alt let go alone, or F10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Left,
    Right,
    Up,
    Down,
    Enter,
    Esc,
    Toggle,
    Letter(char),
    AltLetter(char),
}

/// Where the keyboard is in the bar. `Default`: not in the bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Nav {
    /// The bar has the keyboard: its keys are its own.
    pub on: bool,
    /// The menu lit, or open (0 = File).
    pub menu: usize,
    pub open: bool,
    /// The entry lit in the open menu: none in a menu opened with the mouse.
    pub lit: Option<usize>,
    /// The submenu of the lit entry is open, with the entry lit in it.
    pub sub: Option<Option<usize>>,
}

/// An entry chosen with Enter or its letter: of the open menu, or of its submenu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chosen {
    Entry(usize),
    Sub(usize),
}

/// What a key did: taken by the bar (`used`), and the entry it chose, which then runs as a click
/// on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Step {
    pub used: bool,
    pub chosen: Option<Chosen>,
}

const USED: Step = Step { used: true, chosen: None };

impl Nav {
    /// `key` on the bar, whose menus have the letters `bar`; `menu` and `sub`: the entries of the
    /// open menu and of its open submenu (empty when they are not drawn yet).
    pub(crate) fn key(&mut self, key: Key, bar: &[Option<char>], menu: &[Entry], sub: &[Entry]) -> Step {
        match key {
            Key::Toggle => {
                *self = if self.on { Nav::default() } else { Nav { on: true, ..Nav::default() } };
                return USED;
            }
            Key::AltLetter(c) => {
                if let Some(i) = find(bar.iter().copied(), c) {
                    self.open_at(i);
                    return USED;
                }
                // Inside an open menu Alt + a letter is the letter, as on Windows.
                return if self.open { self.key(Key::Letter(c), bar, menu, sub) } else { Step::default() };
            }
            _ if !self.on => return Step::default(),
            _ => {}
        }
        match self.sub {
            _ if !self.open => self.bar_key(key, bar),
            Some(lit) => self.sub_key(key, lit, bar.len(), sub),
            None => self.menu_key(key, bar.len(), menu),
        }
    }

    /// A menu lit, none open: ← and → move along the bar, ↓, Enter or its letter open one.
    fn bar_key(&mut self, key: Key, bar: &[Option<char>]) -> Step {
        match key {
            Key::Left => self.menu = prev(self.menu, bar.len()),
            Key::Right => self.menu = next(self.menu, bar.len()),
            Key::Down | Key::Enter => self.open_at(self.menu),
            Key::Esc => *self = Nav::default(),
            Key::Letter(c) => {
                if let Some(i) = find(bar.iter().copied(), c) {
                    self.open_at(i);
                }
            }
            _ => {}
        }
        USED
    }

    /// Opens menu `i` with its first entry lit.
    fn open_at(&mut self, i: usize) {
        *self = Nav { on: true, menu: i, open: true, lit: Some(0), sub: None };
    }

    /// A menu open: ↑ and ↓ through its entries (greyed out ones too), → into a submenu or to
    /// the next menu, ← to the menu before, Esc back to the bar.
    fn menu_key(&mut self, key: Key, menus: usize, menu: &[Entry]) -> Step {
        let n = menu.len();
        let lit = self.lit.and_then(|l| menu.get(l));
        match key {
            Key::Down => self.lit = Some(self.lit.map_or(0, |l| next(l, n))),
            Key::Up => self.lit = Some(self.lit.map_or(n.saturating_sub(1), |l| prev(l, n))),
            Key::Right if lit.is_some_and(|e| e.sub && e.enabled) => self.sub = Some(Some(0)),
            Key::Right => self.open_at(next(self.menu, menus)),
            Key::Left => self.open_at(prev(self.menu, menus)),
            Key::Esc => (self.open, self.lit) = (false, None),
            Key::Enter => {
                if let Some(l) = self.lit {
                    return self.choose(l, menu, false);
                }
            }
            Key::Letter(c) => {
                if let Some(l) = find(menu.iter().map(|e| e.letter), c) {
                    self.lit = Some(l);
                    return self.choose(l, menu, false);
                }
            }
            Key::Toggle | Key::AltLetter(_) => {}
        }
        USED
    }

    /// A submenu open: ↑ and ↓ through it, ← or Esc close it, → goes to the next menu.
    fn sub_key(&mut self, key: Key, lit: Option<usize>, menus: usize, sub: &[Entry]) -> Step {
        let n = sub.len();
        match key {
            Key::Down => self.sub = Some(Some(lit.map_or(0, |l| next(l, n)))),
            Key::Up => self.sub = Some(Some(lit.map_or(n.saturating_sub(1), |l| prev(l, n)))),
            Key::Left | Key::Esc => self.sub = None,
            Key::Right => self.open_at(next(self.menu, menus)),
            Key::Enter => {
                if let Some(l) = lit {
                    return self.choose(l, sub, true);
                }
            }
            Key::Letter(c) => {
                if let Some(l) = find(sub.iter().map(|e| e.letter), c) {
                    self.sub = Some(Some(l));
                    return self.choose(l, sub, true);
                }
            }
            Key::Toggle | Key::AltLetter(_) => {}
        }
        USED
    }

    /// Enter on entry `i`: a greyed out one stays lit and does nothing, one with a submenu opens
    /// it, any other is chosen and the bar lets the keyboard go.
    fn choose(&mut self, i: usize, entries: &[Entry], in_sub: bool) -> Step {
        let Some(e) = entries.get(i).filter(|e| e.enabled) else { return USED };
        if e.sub && !in_sub {
            self.sub = Some(Some(0));
            return USED;
        }
        *self = Nav::default();
        Step { used: true, chosen: Some(if in_sub { Chosen::Sub(i) } else { Chosen::Entry(i) }) }
    }
}

fn next(i: usize, n: usize) -> usize {
    if n == 0 { 0 } else { (i + 1) % n }
}

fn prev(i: usize, n: usize) -> usize {
    if n == 0 { 0 } else { (i + n - 1) % n }
}

/// The first of `letters` that is `c`, whatever the case.
fn find(letters: impl Iterator<Item = Option<char>>, c: char) -> Option<usize> {
    letters.into_iter().position(|l| l.is_some_and(|l| l.eq_ignore_ascii_case(&c)))
}

/// What the window gave, for `AltAlone`: the modifiers as they are now, or anything else that
/// makes Alt part of something (a key, a click, the wheel, the window losing the keyboard).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Seen {
    Mods { alt: bool, others: bool },
    Other,
}

/// Alt pressed and let go with nothing in between: no key, click or wheel (the eyedropper with
/// Alt + click, the 3D section with Alt + wheel, Ctrl + Alt + I), no other modifier (AltGr on
/// Windows is Ctrl + Alt), the window not left (Alt + Tab: the release comes late, or never).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AltAlone {
    held: bool,
    clean: bool,
}

impl AltAlone {
    /// `true`: Alt was just let go alone.
    pub(crate) fn see(&mut self, seen: Seen) -> bool {
        match seen {
            Seen::Mods { alt, others } => {
                let alone = self.held && self.clean && !alt && !others;
                if alt && !self.held {
                    self.clean = !others;
                } else if others {
                    self.clean = false;
                }
                self.held = alt;
                alone
            }
            Seen::Other => {
                self.clean = false;
                false
            }
        }
    }

    /// Alt is down now: the letters of the bar are underlined.
    pub(crate) fn held(&self) -> bool {
        self.held
    }
}

/// The letter of `label` among `letters` (text of an entry, its letter): as drawn, with the "*"
/// of an entry that fits only some of the files chosen, or the "✔ " of one that is on.
pub(crate) fn letter_of(letters: &[(String, char)], label: &str) -> Option<char> {
    let bare = label.strip_suffix(" *").unwrap_or(label);
    let bare = bare.strip_prefix("✔ ").unwrap_or(bare);
    letters.iter().find(|(text, _)| text == bare).map(|&(_, c)| c)
}

/// Where `letter` is underlined in `label` (a byte offset): at the start of a word if it starts
/// one, otherwise its first place; `None` if the label does not have it.
pub(crate) fn underlined(label: &str, letter: char) -> Option<usize> {
    let same = |c: char| c.to_lowercase().eq(letter.to_lowercase());
    let mut before = None;
    let mut first = None;
    for (i, c) in label.char_indices() {
        if same(c) {
            if before.is_none_or(|b: char| !b.is_alphanumeric()) {
                return Some(i);
            }
            first = first.or(Some(i));
        }
        before = Some(c);
    }
    first
}

/// The menus of the bar and their entries, as ids of `locales/*.ftl`: the bar itself first, then
/// each menu by the id of its name. One slot per entry; the ids of a slot are the texts the entry
/// can have (Save copy as / Save frame as), shown one at a time. With it the tests check the
/// letters of the entries drawn only now and then (Restore, Undo move…), in every language.
#[cfg(test)]
pub(crate) const MENUS: &[(&str, &[&[&str]])] = &[
    ("bar", &[&["menu-file"], &["menu-edit"], &["menu-image"], &["menu-view"], &["menu-bookmarks"], &["menu-tools"], &["menu-help"]]),
    (
        "menu-file",
        &[
            &["menu-new-window"],
            &["menu-open-location"],
            &["menu-servers"],
            &["menu-new-folder"],
            &["menu-new-image"],
            &["menu-open-clipboard"],
            &["menu-save"],
            &["menu-save-copy", "menu-save-frame"],
            &["menu-export-3d"],
            &["menu-export-drawings"],
            &["menu-compare"],
            &["menu-pages-extract"],
            &["menu-print"],
            // In a trash Restore, elsewhere the pages of a TIFF: never together (#439).
            &["menu-restore", "menu-restore-all", "menu-pages-remove"],
            &["menu-rename"],
            &["menu-delete"],
            &["menu-delete-permanent"],
            &["menu-quit"],
        ],
    ),
    (
        "menu-edit",
        &[
            &["menu-undo", "menu-undo-move", "menu-undo-copy", "menu-undo-save"],
            &["menu-cut"],
            // In the viewer Copy image (Copy frame on a video), then Copy file (#430).
            &["menu-copy", "menu-copy-image", "menu-copy-frame"],
            &["menu-copy-file"],
            // On one picture (#507), and of an area only in the viewer.
            &["menu-copy-text"],
            &["menu-copy-text-other"],
            &["menu-copy-text-area"],
            &["menu-paste"],
            &["menu-take-out-chosen"],
            &["menu-take-out-all"],
            &["menu-restore", "menu-restore-all"],
            &["menu-select-all"],
        ],
    ),
    (
        "menu-image",
        &[&["tf-flip-h"], &["tf-flip-v"], &["tf-rotate-cw"], &["tf-rotate-ccw"], &["tf-rotate-180"], &["menu-edit-image", "menu-edit-pages"], &["menu-rotate-crop"]],
    ),
    (
        "menu-view",
        &[
            &["menu-open-selected"],
            &["menu-back-to-grid"],
            &["menu-full-screen", "menu-leave-full-screen"],
            &["menu-slideshow"],
            &["menu-next"],
            &["menu-prev"],
            // On a PDF First and Last are First file and Last file, with the same letter; its
            // First page and Last page have none (in Italian the View menu has more entries than
            // letters in their texts), and are reached with the arrows.
            &["menu-first", "menu-first-file"],
            &["menu-last", "menu-last-file"],
            &["menu-parent"],
            &["menu-refresh"],
            &["menu-redo-thumbs"],
            &["menu-redo-all-thumbs"],
            // No letter either (`NO_LETTER`).
            &["view-grid"],
            &["view-details"],
            &["sort-by"],
            &["show-menu"],
            &["menu-filter"],
            &["menu-layers", "menu-layers-pdf"],
            &["menu-measure"],
            &["menu-meta"],
        ],
    ),
    ("sort-by", &[&["sort-name"], &["sort-date"], &["sort-size"], &["sort-type"], &["sort-desc"]]),
    ("show-menu", &[&["show-all"], &["show-images"], &["show-videos"], &["show-audio"]]),
    ("menu-meta", &[&["meta-file"], &["meta-camera"], &["meta-shot"], &["meta-image"], &["meta-gps"], &["meta-info"], &["meta-drawing"]]),
    ("menu-bookmarks", &[&["bm-add-image", "bm-add-folder"], &["bm-configure"]]),
    (
        "menu-tools",
        &[
            &["menu-batch"],
            &["menu-resize"],
            &["menu-copy-meta"],
            &["menu-strip-audio"],
            &["menu-extract-audio"],
            &["menu-duplicates"],
            &["menu-encrypt"],
            &["menu-decrypt"],
            &["menu-ocr"],
            &["menu-desktop-icon"],
            &["menu-options"],
        ],
    ),
    ("menu-help", &[&["menu-manual"], &["menu-check-updates"], &["menu-about"]]),
];

/// The entries of `MENUS` that a menu draws only in some places: Restore in a trash, the desktop
/// icon on Windows, Copy file in the viewer, Print… only with the feature `print` (#385; its letter is checked without).
#[cfg(test)]
pub(crate) const NOW_AND_THEN: &[&str] = &[
    "menu-restore",
    "menu-restore-all",
    "menu-desktop-icon",
    // Copy file: only in the viewer (#430).
    "menu-copy-file",
    // On one picture only (#507).
    "menu-copy-text",
    "menu-copy-text-other",
    "menu-copy-text-area",
    #[cfg(any(windows, not(feature = "pdf")))]
    "menu-ocr",
    #[cfg(not(feature = "print"))]
    "menu-print",
];

/// The entries of `MENUS` without a letter, in every language: in Italian View has more entries
/// than letters in their texts. The arrows reach them, and they have keys of their own.
#[cfg(test)]
pub(crate) const NO_LETTER: &[&str] = &["view-grid", "view-details"];

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: [Option<char>; 7] = [Some('F'), Some('E'), Some('I'), Some('V'), Some('B'), Some('T'), Some('H')];

    fn on(enabled: bool, letter: char) -> Entry {
        Entry { letter: Some(letter), enabled, sub: false }
    }

    /// Alt alone (or F10) lights File and opens nothing; → goes along the bar and back round;
    /// ↓ opens the menu lit with its first entry lit; a second Alt lets the bar go.
    #[test]
    fn alt_lights_file_and_the_arrows_go_along() {
        let mut n = Nav::default();
        assert_eq!(n.key(Key::Left, &BAR, &[], &[]), Step::default(), "not in the bar: the arrows are the grid's");
        n.key(Key::Toggle, &BAR, &[], &[]);
        assert_eq!(n, Nav { on: true, ..Nav::default() });
        for _ in 0..5 {
            n.key(Key::Right, &BAR, &[], &[]);
        }
        assert_eq!((n.menu, n.open), (5, false), "Tools lit");
        n.key(Key::Left, &BAR, &[], &[]);
        n.key(Key::Right, &BAR, &[], &[]);
        n.key(Key::Right, &BAR, &[], &[]);
        n.key(Key::Right, &BAR, &[], &[]);
        assert_eq!(n.menu, 0, "after Help, File");
        n.key(Key::Down, &BAR, &[], &[]);
        assert_eq!(n, Nav { on: true, menu: 0, open: true, lit: Some(0), sub: None });
        n.key(Key::Toggle, &BAR, &[], &[]);
        assert_eq!(n, Nav::default());
    }

    /// In a menu ↑ and ↓ go round its entries, the greyed out ones too; Enter on one of these does
    /// nothing, on another chooses it and lets the bar go. Esc closes the menu, a second Esc lets
    /// the bar go.
    #[test]
    fn up_down_reach_greyed_entries_enter_chooses() {
        let menu = [on(true, 'O'), on(false, 'S'), on(true, 'Q')];
        let mut n = Nav::default();
        n.key(Key::AltLetter('f'), &BAR, &menu, &[]);
        assert_eq!((n.open, n.lit), (true, Some(0)), "Alt + F: File open");
        n.key(Key::Down, &BAR, &menu, &[]);
        assert_eq!(n.lit, Some(1), "the greyed out entry is reached");
        assert_eq!(n.key(Key::Enter, &BAR, &menu, &[]), USED, "and does nothing");
        assert!(n.open);
        n.key(Key::Up, &BAR, &menu, &[]);
        n.key(Key::Up, &BAR, &menu, &[]);
        assert_eq!(n.lit, Some(2), "round from the first to the last");
        assert_eq!(n.key(Key::Enter, &BAR, &menu, &[]).chosen, Some(Chosen::Entry(2)));
        assert_eq!(n, Nav::default());
        n.key(Key::AltLetter('F'), &BAR, &menu, &[]);
        n.key(Key::Esc, &BAR, &menu, &[]);
        assert_eq!((n.on, n.open, n.menu), (true, false, 0), "Esc: back to File lit");
        n.key(Key::Esc, &BAR, &menu, &[]);
        assert_eq!(n, Nav::default(), "a second Esc: out of the bar");
    }

    /// The letters: Alt + a letter opens the menu that has it, from anywhere; in an open menu the
    /// letter alone chooses the entry (a greyed out one is only lit); one no menu has is not taken.
    #[test]
    fn letters_open_and_choose() {
        let menu = [on(true, 'O'), on(false, 'S'), on(true, 'Q')];
        let mut n = Nav::default();
        assert_eq!(n.key(Key::AltLetter('x'), &BAR, &menu, &[]), Step::default());
        assert_eq!(n.key(Key::Letter('f'), &BAR, &menu, &[]), Step::default(), "a letter alone outside the bar is the grid's");
        n.key(Key::AltLetter('t'), &BAR, &menu, &[]);
        assert_eq!((n.menu, n.open), (5, true));
        n.key(Key::Letter('s'), &BAR, &menu, &[]);
        assert_eq!((n.lit, n.open), (Some(1), true), "greyed out: lit, not chosen");
        assert_eq!(n.key(Key::Letter('q'), &BAR, &menu, &[]).chosen, Some(Chosen::Entry(2)));
        n.key(Key::Toggle, &BAR, &menu, &[]);
        n.key(Key::Letter('v'), &BAR, &menu, &[]);
        assert_eq!((n.menu, n.open), (3, true), "with the bar lit, the letter alone opens a menu");
    }

    /// A submenu: → or Enter on its entry opens it with the first entry lit, ← or Esc close it,
    /// → in it goes on to the next menu; Enter in it chooses.
    #[test]
    fn submenus() {
        let menu = [on(true, 'R'), Entry { letter: Some('S'), enabled: true, sub: true }];
        let sub = [on(true, 'N'), on(true, 'D')];
        let mut n = Nav { on: true, menu: 3, open: true, lit: Some(1), sub: None };
        n.key(Key::Right, &BAR, &menu, &[]);
        assert_eq!(n.sub, Some(Some(0)));
        n.key(Key::Down, &BAR, &menu, &sub);
        n.key(Key::Esc, &BAR, &menu, &sub);
        assert_eq!((n.sub, n.lit, n.open), (None, Some(1), true), "Esc: back one step");
        n.key(Key::Enter, &BAR, &menu, &[]);
        n.key(Key::Left, &BAR, &menu, &sub);
        assert_eq!(n.sub, None);
        n.key(Key::Letter('s'), &BAR, &menu, &[]);
        assert_eq!(n.key(Key::Letter('d'), &BAR, &menu, &sub).chosen, Some(Chosen::Sub(1)));
        let mut n = Nav { on: true, menu: 3, open: true, lit: Some(1), sub: Some(Some(0)) };
        n.key(Key::Right, &BAR, &menu, &sub);
        assert_eq!((n.menu, n.lit, n.sub), (4, Some(0), None), "→ in a submenu: the next menu");
        n.key(Key::Left, &BAR, &menu, &sub);
        assert_eq!(n.menu, 3, "← in a menu: the one before");
    }

    /// A menu opened with the mouse has nothing lit: ↓ lights the first entry, ↑ the last.
    #[test]
    fn a_menu_opened_with_the_mouse() {
        let menu = [on(true, 'A'), on(true, 'B'), on(true, 'C')];
        let mut n = Nav { on: true, menu: 1, open: true, lit: None, sub: None };
        assert_eq!(n.key(Key::Enter, &BAR, &menu, &[]), USED, "nothing lit: Enter chooses nothing");
        n.key(Key::Up, &BAR, &menu, &[]);
        assert_eq!(n.lit, Some(2));
        let mut n = Nav { on: true, menu: 1, open: true, lit: None, sub: None };
        n.key(Key::Down, &BAR, &menu, &[]);
        assert_eq!(n.lit, Some(0));
    }

    /// Alt alone toggles the bar; Alt with a key, a click, the wheel, another modifier or the
    /// window left in between does not.
    #[test]
    fn alt_alone_only() {
        let mods = |alt, others| Seen::Mods { alt, others };
        let press = |w: &mut AltAlone, between: &[Seen]| {
            w.see(mods(true, false));
            for &s in between {
                w.see(s);
            }
            w.see(mods(false, false))
        };
        let mut w = AltAlone::default();
        assert!(press(&mut w, &[]), "Alt alone");
        assert!(!press(&mut w, &[Seen::Other]), "Alt + click, wheel, key, the window left");
        assert!(!press(&mut w, &[mods(true, true), mods(true, false)]), "Ctrl + Alt");
        assert!(press(&mut w, &[]), "and alone again after");
        // Ctrl first, then Alt (AltGr on Windows, Ctrl + Alt + I): never alone.
        w.see(mods(false, true));
        w.see(mods(true, true));
        assert!(w.held());
        assert!(!w.see(mods(false, false)));
        assert!(!w.see(mods(false, false)), "a release without a press");
    }

    #[test]
    fn letters_of_labels_and_where_they_are() {
        let letters = vec![("Save as…".to_string(), 'A'), ("Layers of the drawing".to_string(), 'L')];
        assert_eq!(letter_of(&letters, "Save as… *"), Some('A'));
        assert_eq!(letter_of(&letters, "✔ Layers of the drawing"), Some('L'));
        assert_eq!(letter_of(&letters, "My bookmark"), None);
        assert_eq!(underlined("Save as…", 'A'), Some(5), "at the start of a word first");
        assert_eq!(underlined("Rinomina…", 'M'), Some(4), "otherwise the first place");
        assert_eq!(underlined("File", 'x'), None);
        assert_eq!(underlined("Èsci", 'è'), Some(0));
    }

    /// Two entries of the same menu never share a letter, in any language, the entries shown only
    /// now and then too; every letter of the .ftl files is of an entry of `MENUS` and the other
    /// way round.
    #[test]
    fn no_two_entries_of_a_menu_share_a_letter() {
        for (lang, ftl) in [("en", include_str!("../../locales/en.ftl")), ("it", include_str!("../../locales/it.ftl"))] {
            let letters: std::collections::HashMap<&str, char> = ftl
                .lines()
                .filter_map(|l| l.strip_prefix("letter-")?.split_once(" = "))
                .map(|(id, c)| (id.trim(), c.trim().chars().next().unwrap().to_ascii_uppercase()))
                .collect();
            let ids: std::collections::HashSet<&str> = MENUS.iter().flat_map(|m| m.1.iter().flat_map(|s| s.iter().copied())).collect();
            let mut missing: Vec<_> = ids.iter().filter(|id| !letters.contains_key(*id) && !NO_LETTER.contains(id)).collect();
            let mut extra: Vec<_> = letters.keys().filter(|id| !ids.contains(*id)).collect();
            missing.sort();
            extra.sort();
            assert!(missing.is_empty() && extra.is_empty(), "{lang}: without a letter {missing:?}, not in MENUS {extra:?}");
            for (menu, slots) in MENUS {
                let mut seen: Vec<(char, &str)> = Vec::new();
                for slot in *slots {
                    let mut mine: Vec<char> = slot.iter().filter_map(|id| letters.get(id).copied()).collect();
                    mine.sort_unstable();
                    mine.dedup();
                    for c in mine {
                        if let Some((_, other)) = seen.iter().find(|s| s.0 == c) {
                            panic!("{lang}, {menu}: {c} for {other} and {}", slot[0]);
                        }
                        seen.push((c, slot[0]));
                    }
                }
            }
        }
    }
}
