//! Names typed in the grid (#350): the jump to a name (letters typed in the grid) and the filter
//! (Ctrl+I), without egui. Case does not count, nor accents (`IGNORE_ACCENTS`); `*` stands for any
//! run of letters. The jump looks for a name that starts with the text, the filter for one that
//! contains it, or that matches it whole when it has a `*` (`*.jpg`: the names ending in `.jpg`).

use crate::source::{self, Listing};

// Choices of #350 that Piero has not decided yet (30/11): proposals, each one changed here alone.

/// Seconds without keys after which the jump box closes, and the next letter starts a new
/// search (GTK's lists: 5 s; Dolphin, which shows no box, 1 s).
pub(crate) const JUMP_SECS: f64 = 5.0;
/// Accents do not count: `perche` finds `Perché`, `e` finds `È` (Dolphin).
pub(crate) const IGNORE_ACCENTS: bool = true;
/// The filter hides the folders too, by their name (Dolphin); `false`: folders always shown.
pub(crate) const FILTER_FOLDERS: bool = true;
/// The filter closes when another folder opens (Dolphin, unless its lock is pressed); `false`: it
/// goes on in the next folder.
pub(crate) const FILTER_CLOSES_ON_LEAVE: bool = true;

/// `c` in lower case, without its accent (`IGNORE_ACCENTS`); `None` for a combining accent alone
/// (a name written decomposed, "e" then the accent, as macOS writes them).
fn plain(c: char) -> Option<char> {
    if !IGNORE_ACCENTS {
        return Some(c);
    }
    if ('\u{300}'..='\u{36f}').contains(&c) {
        return None;
    }
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ğ' | 'ģ' => 'g',
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => 'i',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ŕ' | 'ř' => 'r',
        'ś' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ț' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        c => c,
    })
}

/// `s` as it is compared: lower case, accents taken away (`plain`).
pub(crate) fn fold(s: &str) -> Vec<char> {
    s.chars().flat_map(char::to_lowercase).filter_map(plain).collect()
}

/// `name` matches `pattern` whole, where `*` stands for any run of characters, none too. Both
/// folded. The usual walk with one step back to the last `*`: no recursion, linear in practice.
fn glob(name: &[char], pattern: &[char]) -> bool {
    let (mut n, mut p) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, n));
            p += 1;
        } else if p < pattern.len() && pattern[p] == name[n] {
            n += 1;
            p += 1;
        } else if let Some((sp, sn)) = star {
            p = sp + 1;
            n = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// What a name typed in the grid is compared with, folded once.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pattern(Vec<char>);

impl Pattern {
    /// The jump: names starting with `text` (`*` inside it as anywhere).
    pub(crate) fn jump(text: &str) -> Self {
        let mut p = fold(text);
        p.push('*');
        Pattern(p)
    }

    /// The filter: names containing `text`, or matching it whole when it has a `*`.
    pub(crate) fn filter(text: &str) -> Self {
        let mut p = fold(text);
        if !p.contains(&'*') {
            p.insert(0, '*');
            p.push('*');
        }
        Pattern(p)
    }

    pub(crate) fn matches(&self, name: &str) -> bool {
        glob(&fold(name), &self.0)
    }
}

/// The first of `names` that `pattern` matches from `from` on (`from` itself included), round the
/// end of the list; going back (`back`) from `from` towards the start, then from the end.
pub(crate) fn find<S: AsRef<str>>(names: &[S], pattern: &Pattern, from: usize, back: bool) -> Option<usize> {
    let n = names.len();
    if n == 0 {
        return None;
    }
    let from = from % n;
    (0..n).map(|k| if back { (from + n - k) % n } else { (from + k) % n }).find(|&i| pattern.matches(names[i].as_ref()))
}

/// Where the jump goes for `text` among `names` (the grid's folders and files, in order), the
/// item `selected` being selected (`None`: nothing). The first letter (`fresh`) looks from the
/// item after the selected one, so the same letter typed again after a pause goes on; the
/// following letters from the selected one, which may still match. A letter typed again and
/// again (`pp`) with no name starting so goes to the next item starting with that letter (Dolphin).
pub(crate) fn jump_to<S: AsRef<str>>(names: &[S], text: &str, selected: Option<usize>, fresh: bool) -> Option<usize> {
    let next = selected.map_or(0, |s| s + 1);
    let from = if fresh { next } else { selected.unwrap_or(0) };
    if let Some(i) = find(names, &Pattern::jump(text), from, false) {
        return Some(i);
    }
    let mut chars = fold(text).into_iter();
    let first = chars.next()?;
    let repeated = chars.len() > 0 && chars.all(|c| c == first);
    repeated.then(|| find(names, &Pattern::jump(&first.to_string()), next, false)).flatten()
}

/// The listing `full` with only the items whose name the filter `text` lets through (folders
/// only if `FILTER_FOLDERS`); an empty text lets everything through.
pub(crate) fn filtered(full: &Listing, text: &str) -> Listing {
    let mut l = full.clone();
    l.played = Default::default();
    if text.is_empty() {
        return l;
    }
    let pattern = Pattern::filter(text);
    if FILTER_FOLDERS {
        l.dirs.retain(|d| pattern.matches(source::name(d)));
    }
    l.files.retain(|f| pattern.matches(source::name(&f.path)));
    l
}

/// The open jump: the text typed so far, when the last key came, whether nothing matched.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Jump {
    pub(crate) text: String,
    pub(crate) last: f64,
    pub(crate) missed: bool,
}

impl Jump {
    /// Past `JUMP_SECS` without keys at `now`: the box closes.
    pub(crate) fn expired(&self, now: f64) -> bool {
        now - self.last > JUMP_SECS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::File;

    #[test]
    fn case_and_accents_do_not_count() {
        assert!(Pattern::jump("ph").matches("Photos"));
        assert!(Pattern::jump("PH").matches("photos"));
        assert!(Pattern::jump("perche").matches("Perché.jpg"));
        assert!(Pattern::jump("e").matches("Èstate"));
        assert!(Pattern::jump("perché").matches("perche.jpg"));
        // Written decomposed: "e" and the combining accent.
        assert!(Pattern::jump("perche").matches("perche\u{301}.jpg"));
        assert!(Pattern::filter("citta").matches("Le città.png"));
        assert!(!Pattern::jump("ph").matches("aphid.jpg"));
    }

    #[test]
    fn star_in_the_jump_and_in_the_filter() {
        // The jump: the start of the name, `*` anywhere.
        assert!(Pattern::jump("*mare").matches("Vacanze al mare.jpg"));
        assert!(Pattern::jump("*.mp4").matches("clip.mp4"));
        assert!(Pattern::jump("v*mare").matches("Vacanze al mare.jpg"));
        assert!(!Pattern::jump("mare").matches("Vacanze al mare.jpg"));
        // The filter: contains, or whole with a `*`.
        assert!(Pattern::filter("mare").matches("Vacanze al mare.jpg"));
        assert!(Pattern::filter("*.jpg").matches("a.JPG"));
        assert!(!Pattern::filter("*.jpg").matches("a.jpg.txt"));
        assert!(Pattern::filter("IMG_*").matches("img_2024-01.heic"));
        assert!(!Pattern::filter("IMG_*").matches("old IMG_1.jpg"));
        assert!(Pattern::filter("*").matches("anything"));
        assert!(Pattern::filter("a*b*c").matches("aXXbYYc"));
        assert!(!Pattern::filter("a*b*c").matches("aXXbYY"));
        assert!(Pattern::filter("").matches("x"));
        // The usual walk back to the last star: "*ab" in "aab".
        assert!(Pattern::filter("*ab").matches("aab"));
    }

    #[test]
    fn find_goes_round_the_end_both_ways() {
        let names = ["apple", "pear", "plum", "peach", "fig"];
        let p = Pattern::jump("p");
        assert_eq!(find(&names, &p, 0, false), Some(1));
        assert_eq!(find(&names, &p, 2, false), Some(2));
        assert_eq!(find(&names, &p, 4, false), Some(1));
        assert_eq!(find(&names, &p, 0, true), Some(3));
        assert_eq!(find(&names, &p, 2, true), Some(2));
        assert_eq!(find(&names, &Pattern::jump("x"), 0, false), None);
        assert_eq!(find::<&str>(&[], &p, 0, false), None);
    }

    #[test]
    fn jump_from_the_selected_item() {
        let names = ["Photos", "papers", "pears.jpg", "plum.jpg", "z.jpg"];
        // Nothing selected: the first that starts so.
        assert_eq!(jump_to(&names, "p", None, true), Some(0));
        // The first letter goes on from the item after the selected one.
        assert_eq!(jump_to(&names, "p", Some(0), true), Some(1));
        // The letters after it stay on the selected item when it still matches.
        assert_eq!(jump_to(&names, "pa", Some(1), false), Some(1));
        assert_eq!(jump_to(&names, "pe", Some(1), false), Some(2));
        // Round the end.
        assert_eq!(jump_to(&names, "ph", Some(4), true), Some(0));
        // The same letter again with no name "pp": the next item starting with "p".
        assert_eq!(jump_to(&names, "pp", Some(1), false), Some(2));
        assert_eq!(jump_to(&names, "ppp", Some(3), false), Some(0));
        // Nothing matches: nowhere.
        assert_eq!(jump_to(&names, "q", Some(1), true), None);
        assert_eq!(jump_to(&names, "pq", Some(1), false), None);
    }

    #[test]
    fn the_filter_keeps_what_matches() {
        let f = |p: &str| File { path: p.into(), size: 1, modified: String::new() };
        let full = Listing {
            dirs: vec!["sea/".into(), "Mare 2024/".into()],
            files: vec![f("mare.jpg"), f("Al mare.png"), f("monti.jpg")],
            trash: Some(".eyecansee-trash/".into()),
            ..Default::default()
        };
        let l = filtered(&full, "mare");
        assert_eq!(l.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["mare.jpg", "Al mare.png"]);
        assert_eq!(l.dirs, if FILTER_FOLDERS { vec!["Mare 2024/".to_string()] } else { full.dirs.clone() });
        assert_eq!(l.trash, full.trash);
        let l = filtered(&full, "*.jpg");
        assert_eq!(l.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["mare.jpg", "monti.jpg"]);
        let l = filtered(&full, "");
        assert_eq!((l.dirs.len(), l.files.len()), (2, 3));
    }

    #[test]
    fn the_box_closes_after_the_pause() {
        let j = Jump { text: "p".into(), last: 10.0, missed: false };
        assert!(!j.expired(10.0 + JUMP_SECS));
        assert!(j.expired(10.0 + JUMP_SECS + 0.1));
    }
}
