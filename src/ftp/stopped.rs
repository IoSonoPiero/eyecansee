//! Why a deletion on FTP stopped, or a move left its originals (`tree.rs`), said with the name that
//! stopped it (NOMSP, Piero, 23/12: "could not be checked" told neither): a name that could be
//! mistaken for another (`Item::sure`), or a folder that may be a link to another one.

use super::listing::Item;
use crate::i18n::I18n;
use crate::save_dialogs::md;
use crate::source::{Error, name};

/// A name that could be mistaken for another: `folder\u{1}name`, the folder holding it first.
pub(crate) const NAME: &str = "delete-name-unsure";

/// A folder that the server's listings do not tell from a link: its name.
pub(crate) const FOLDER: &str = "delete-folder-or-link";

/// The error of the name `odd`, in the folder `dir`.
pub(super) fn by_name(dir: &str, odd: &str) -> Error {
    log!("ftp: {odd:?} in {dir:?} could be another item's name; left alone");
    (NAME, format!("{}\u{1}{odd}", place(dir)))
}

/// The error of the folder `dir`, not told from a link (`tree::Folder::Unknown`).
pub(super) fn by_folder(dir: &str) -> Error {
    log!("ftp: {dir:?} not told from a link to a folder: the server's listings do not say; left alone");
    (FOLDER, place(dir).to_string())
}

/// The name of the folder `dir`, "/" for the top one.
fn place(dir: &str) -> &str {
    Some(name(dir)).filter(|n| !n.is_empty()).unwrap_or("/")
}

/// Of `items`, the name that can be mistaken for another one's, as the server writes it
/// (`Item::written`): the first with a space in front, or else with " -> ", or else one listed
/// twice. `None` where no name is so: a listing that cannot be read for sure for another reason (DOS).
pub(super) fn odd_name<'a>(items: impl Iterator<Item = &'a Item>) -> Option<String> {
    let named: Vec<&str> = items.filter(|f| !f.sure).map(|f| f.written.as_deref().unwrap_or(&f.name)).collect();
    let mut seen = std::collections::HashSet::new();
    let twice = || named.iter().find(|n| !seen.insert(**n));
    let found = named.iter().find(|n| spaced(n)).or_else(|| named.iter().find(|n| n.contains(" -> "))).or_else(twice);
    found.map(|n| n.to_string())
}

fn spaced(name: &str) -> bool {
    name.starts_with(char::is_whitespace)
}

/// Whether `e` is an error of this module.
pub(crate) fn ours(e: &Error) -> bool {
    e.0 == NAME || e.0 == FOLDER
}

/// The sentence of an error of this module; `None` for the others. `bold`: for a message window.
pub(crate) fn said(i18n: &I18n, id: &str, detail: &str, bold: bool) -> Option<String> {
    text(i18n, [id, id], (id, detail), bold)
}

/// Why a move left originals where they were, for the line under their count (Markdown).
pub(crate) fn kept(i18n: &I18n, (id, detail): &Error) -> Option<String> {
    text(i18n, ["transfer-kept-name", "transfer-kept-folder"], (id, detail), true)
}

/// The message of the error `(id, detail)`, the first of `ids` for a name and the second for a
/// folder. The spaces in front of a name are no-break ones: at the end of a line the others go.
fn text(i18n: &I18n, ids: [&str; 2], (id, detail): (&str, &str), bold: bool) -> Option<String> {
    let keep = |s: &str| if bold { md(s) } else { s.to_string() };
    let say = |id: &str, args: &[(&str, &str)]| if bold { i18n.t_args(id, args) } else { i18n.t_plain(id, args) };
    if id == FOLDER {
        return Some(say(ids[1], &[("name", &keep(detail))]));
    }
    let (folder, odd) = detail.split_once('\u{1}').filter(|_| id == NAME)?;
    let bare = odd.trim_start();
    let shown = format!("{}{bare}", crate::human::NBSP.to_string().repeat(odd.chars().count() - bare.chars().count()));
    Some(say(ids[0], &[("folder", &keep(folder)), ("name", &keep(&shown)), ("space", if spaced(odd) { "yes" } else { "no" })]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audit 30/12 N03.d4: of names listed twice, the first whose name was there already, as before
    /// the names seen were kept in a set. Made-up names; those read for sure are left out.
    #[test]
    fn the_first_name_listed_twice() {
        let item = |name: &str, sure| Item { name: name.into(), dir: false, link: false, size: 1, modified: std::time::UNIX_EPOCH, unique: None, sized: false, listed: false, sure, written: None, front: None };
        let odd = |names: &[&str]| odd_name(names.iter().map(|n| item(n.trim_start_matches('='), n.starts_with('='))).collect::<Vec<_>>().iter());
        assert_eq!(odd(&["a", "b", "c", "b", "a"]).as_deref(), Some("b"));
        assert_eq!(odd(&["=a", "=a", "b"]), None);
        assert_eq!(odd(&["a", "a", "b -> c"]).as_deref(), Some("b -> c"));
    }
}
