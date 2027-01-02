//! The lines of a folder's listing (MLSD or LIST) as items, with the links told apart.
//!
//! A link can hide in MLSD: the server describes the link itself (its size is the length of the
//! path it holds) and MLSD has no standard word for a link, so SFTPGo, on a Hetzner Storage Box,
//! says "Type=file;Size=1" for a link to "." (2026-11-21). Its LIST says it, with the letter Go
//! gives a link: "Lrwxrwxrwx" (`io/fs`, `FileMode::String`: "L: symbolic link"; Go's "l" is
//! something else, exclusive use), which the parser of `suppaftp` knew only as "l". So when MLSD
//! shows a small file, one LIST of the same folder tells which items are links (`mark_links`).
//!
//! The parser of `suppaftp` may read two names alike: it drops the spaces before a name of LIST
//! (given back to it since SPX and SPC, `spaces.rs`) and cuts the name of a link at its first " -> "
//! (given back to it where its size tells it: `link_name`, LISTLN; up to suppaftp 10, also one of MLSD at its
//! last ";" and without its spaces in front; since 13 MLSD names are read whole). On vsftpd a
//! folder " x" beside a link "x" was read as a second "x", and a deletion went down the link
//! (third round of the review of 19/12). So each name is checked against its line (`Item::sure`).
//! A name read whole with a space at its end is sure (21/12, `spaces_live` on vsftpd, ProFTPD,
//! pyftpdlib and a Storage Box: a folder "x " beside a link "x" deleted and moved alone, the link
//! untouched); one with a space in front never, on every server (review of 21/12: where MLSD has
//! no "." nor ".." and LIST drops the space, a folder " x" was found only once gone down, after
//! the files listed before it had gone).

use std::collections::HashMap;
use std::time::SystemTime;

use suppaftp::list::{File, ListParser};

use super::spaces::{self, Front};

/// A file of MLSD up to this size may be a link (the length of a path, at most `PATH_MAX` on
/// Linux): then the folder is listed again with LIST (`may_hide_links`).
pub(super) const LINK_SIZE: u64 = 4096;

/// An item of a folder, "." and ".." left out.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Item {
    pub name: String,
    pub dir: bool,
    /// A link: to a folder or to a file, which only the server can tell (`Server::entry_is_dir`).
    pub link: bool,
    /// Of a link, the length of what it holds.
    pub size: u64,
    pub modified: SystemTime,
    /// Of MLSD, its `unique` fact (`unique`).
    pub unique: Option<String>,
    /// Of MLSD, whether it has a `size` fact: ProFTPD gives one to a link it shows as a folder,
    /// and none to a folder (19/12, FCU).
    pub sized: bool,
    /// Shown as it is by LIST, which writes a link as one on the servers that list every link
    /// (`tree::lists_links`): a line of LIST, or an item of MLSD that the LIST of the same folder
    /// shows, not as a link (`mark_links`).
    pub listed: bool,
    /// Its name read for sure: as its line writes it (`sure_list`, `sure_mlsd`), with no space in
    /// front (`readable`), and no other item of the listing with that name, byte for byte; of
    /// MLSD, no line of LIST of that name that is not so (`mark_links`). A folder or a link not so
    /// is never gone down nor deleted (`tree.rs`): its path may be another item's.
    pub sure: bool,
    /// Its name as LIST writes it, where the one read is another: with the space in front, or of
    /// a link whose size does not tell it all that comes before its last " -> " (`written_other`); of MLSD, that of the line
    /// of LIST read as this name (`mark_links`). Only to be said (`stopped::odd_name`).
    pub written: Option<String>,
    /// Of LIST, the spaces before the name, until it is told whose they are (`spaces.rs`).
    pub front: Option<Front>,
}

impl Item {
    /// Its date in Unix seconds; 0 where the listing gives none.
    pub(super) fn seconds(&self) -> Option<i64> {
        self.modified.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs() as i64)
    }
}

impl From<File> for Item {
    fn from(f: File) -> Self {
        Item { name: f.name().to_string(), dir: f.is_directory(), link: f.is_symlink(), size: f.size() as u64, modified: f.modified(), unique: None, sized: false, listed: false, sure: false, written: None, front: None }
    }
}

/// A line of LIST as `suppaftp` reads it: a link with Go's letter ("Lrwxrwxrwx") as one with the
/// usual "l", and without the sign `ls` puts right after the permissions, "+" (an ACL), "."
/// (SELinux) or "@" (macOS): `suppaftp` refused the line, and the item was not seen (26/12,
/// FTPLST). Only a letter followed by the nine of the permissions; nothing after the sign changes.
fn usual(line: &str) -> std::borrow::Cow<'_, str> {
    if !line.get(1..10).is_some_and(|p| p.chars().all(|c| "-rwxsStT".contains(c))) {
        return line.into();
    }
    let (mode, rest) = line.split_at(10);
    let rest = rest.strip_prefix(['+', '.', '@']).unwrap_or(rest);
    format!("{}{rest}", mode.replace('L', "l")).into()
}

/// A line of MLSD as `suppaftp` reads it: a link as ProFTPD ("type=OS.unix=symlink",
/// "type=OS.unix=slink:<where>") and Pure-FTPd ("type=OS.unix=slink:") write it by default, as
/// one with "type=link"; `suppaftp` refused the line, and the link was not seen (audit 27/11 DS7,
/// Q2). Without its `UNIX.mode`, which no `Item` has: of five digits, as ProFTPD writes a special
/// bit ("02775"), `suppaftp` 13 refused the line, and the item was not seen (26/12, FTPBIT).
/// Only the facts are looked at, up to the first "; ", as `suppaftp` and `fact` read them (none in
/// a line that starts with a space; without a "; ", up to the last ";").
fn usual_mlsd(line: &str) -> String {
    let is_link = |fact: &str| {
        let fact = fact.to_ascii_lowercase();
        fact == "type=os.unix=symlink" || fact.starts_with("type=os.unix=slink:")
    };
    let is_mode = |fact: &str| fact.split_once('=').is_some_and(|(key, _)| key.eq_ignore_ascii_case("unix.mode"));
    let end = if line.starts_with(' ') { 0 } else { line.find("; ").or_else(|| line.rfind(';')).unwrap_or(0) };
    let (facts, name) = line.split_at(end);
    let facts: Vec<&str> = facts.split(';').filter(|f| !is_mode(f)).map(|f| if is_link(f) { "type=link" } else { f }).collect();
    facts.join(";") + name
}

/// A listed item: a line of MLSD, or of LIST (Unix or DOS). A line that cannot be read is
/// written in the log (it was dropped without a word). Not LIST as `File::from_str` reads it:
/// that ends with the reader of MLSD, which takes any text for a file ("total 12" too).
pub(super) fn parse(line: &str, mlsd: bool) -> Option<Item> {
    let f = match mlsd {
        true => ListParser::parse_mlsd(&usual_mlsd(line)).ok().map(Item::from),
        false => parse_list(line),
    };
    if f.is_none() {
        log!("ftp: listed line not understood, left out: {line:?}");
    }
    f
}

/// `parse` of a line of LIST, nothing written in the log. The name of a link as its size tells it
/// (`link_name`), where it does.
fn parse_list(line: &str) -> Option<Item> {
    let mut f = ListParser::parse_posix(&usual(line)).or_else(|_| ListParser::parse_dos(line)).ok().map(Item::from)?;
    // Only "l": a file or a folder may have " -> " in its name, and Go's "L" has no "-> where".
    if line.starts_with('l')
        && let Some(name) = written_name(line).and_then(|written| link_name(written.trim_start(), f.size))
    {
        f.name = name.to_string();
    }
    Some(f)
}

/// The `unique` fact of a line of MLST or MLSD (its facts end at the first "; ", before the name).
pub(super) fn unique(line: &str) -> Option<String> {
    Some(fact(line, "unique")?.to_string()).filter(|u| !u.is_empty())
}

/// The fact `key` of a line of MLST or MLSD, its name in any capitals.
pub(super) fn fact<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let (facts, _) = line.trim_start().split_once("; ")?;
    facts.split(';').find_map(|f| f.split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v))
}

/// The `unique` of a folder listed with MLSD and of the folder above it, as its lines "."
/// (`type=cdir`) and ".." (`type=pdir`) give them; `None` where it gives none (LIST, a server
/// that leaves those lines out or has no `unique`). The ".." of a folder reached through a link
/// is the folder above the one it leads to (ProFTPD, 19/12, FCU).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Dots {
    pub here: Option<String>,
    pub above: Option<String>,
}

/// The `Dots` of a listing's text of MLSD.
pub(super) fn dots(text: &str) -> Dots {
    let mut dots = Dots::default();
    for line in text.lines() {
        match fact(line, "type").map(str::to_ascii_lowercase).as_deref() {
            Some("cdir") => dots.here = unique(line),
            Some("pdir") => dots.above = unique(line),
            _ => {}
        }
    }
    dots
}

/// The items of a listing's text, "." and ".." left out. Of LIST, spaces that the lines do not tell
/// from the names' are taken for the server's; `Server::read_list` asks it.
pub(super) fn items(text: &str, mlsd: bool) -> Vec<Item> {
    let mut found = read(text, mlsd).0;
    spaces::by_names(&mut found, &[]);
    without_dots(found)
}

/// Whether the answer to `LIST -a` has a line ".": without one the option was not understood, as
/// vsftpd understands it (19/12, in podman).
pub(super) fn dotted(text: &str) -> bool {
    text.lines().any(|l| parse_list(l.trim_end_matches('\r')).is_some_and(|f| f.name == "."))
}

pub(super) fn without_dots(mut items: Vec<Item>) -> Vec<Item> {
    items.retain(|f| f.name != "." && f.name != "..");
    items
}

/// The items of a listing's text, "." and ".." too, those of LIST with the names as `parse_list`
/// reads them (`Item::front`), and whether a line was not understood ("total 12", which LIST of
/// `ls -l` starts with, is no item, and is understood). Two names that differ in the spaces in
/// front alone are not `sure`, as two alike.
pub(super) fn read(text: &str, mlsd: bool) -> (Vec<Item>, bool) {
    let (mut found, mut unread) = (Vec::new(), false);
    for l in text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.is_empty()) {
        match parse(l, mlsd) {
            Some(f) if mlsd => found.push(Item { unique: unique(l), sized: fact(l, "size").is_some(), sure: sure_mlsd(l, &f.name), ..f }),
            Some(f) => found.push(Item { listed: true, sure: sure_list(l, &f), written: written_other(l, &f), front: Front::of(l, &f), ..f }),
            None => unread |= !l.strip_prefix("total ").is_some_and(|n| n.trim().parse::<u64>().is_ok()),
        }
    }
    let mut count: HashMap<String, usize> = HashMap::new();
    for f in &found {
        *count.entry(f.name.clone()).or_default() += 1;
    }
    for f in found.iter_mut().filter(|f| count[&f.name] > 1) {
        f.sure = false;
    }
    (found, unread)
}

/// Whether the name of `f`, read from a line of LIST (`parse_list`), is the line's: what follows
/// the date and one space, whole, with no space in front (`readable`); of a link ("l") up to the
/// " -> " its size tells (`link_name`), or its only one, of a link of Go ("L", no "-> where") with no
/// " -> ". A line of DOS never.
fn sure_list(line: &str, f: &Item) -> bool {
    let Some(written) = written_name(line) else { return false };
    // Looked for from both ends: in "a -> -> b" there are two, which share a space.
    let only = || written.split_once(" -> ").filter(|(name, _)| written.rfind(" -> ") == Some(name.len())).map(|(name, _)| name);
    let whole = match line.chars().next() {
        Some('l') => link_name(written, f.size).or_else(only),
        Some('L') if !written.contains(" -> ") => Some(written),
        Some('-' | 'd') => Some(written),
        _ => None,
    };
    whole == Some(f.name.as_str()) && readable(&f.name)
}

/// The name of a link in `text`, "<name> -> <where>", told by `size`, which servers give a link: the
/// length in bytes of <where>. So also where the name or <where> holds " -> " (LISTLN: the link
/// `x.jpg -> y.jpg` was read as a second `x.jpg`, and a deletion of it deleted the file beside it).
/// `None` where no " -> " is at that place (a server that gives another size), or a letter was not
/// UTF-8: its bytes are not those counted.
fn link_name(text: &str, size: u64) -> Option<&str> {
    let at = text.len().checked_sub(4)?.checked_sub(usize::try_from(size).ok()?)?;
    (at > 0 && text.as_bytes()[at..].starts_with(b" -> ") && !text.contains('\u{FFFD}')).then(|| &text[..at])
}

/// The text of a line of LIST after its eighth field (`ls -l`: type and permissions, links,
/// owner, group, size, month, day, time or year) and one space: where the name is written.
pub(super) fn written_name(line: &str) -> Option<&str> {
    let mut rest = line;
    for _ in 0..8 {
        rest = rest.trim_start_matches(' ');
        rest = &rest[rest.find(' ')?..];
    }
    rest.strip_prefix(' ')
}

/// The name a line of LIST writes, where it is not the one read, that of `f` (`Item::written`); `None`
/// too where the line has other columns, so that what is after the eighth is not it.
fn written_other(line: &str, f: &Item) -> Option<String> {
    let written = written_name(line)?;
    let last = || written.rsplit_once(" -> ").map_or(written, |(n, _)| n);
    let written = if line.starts_with('l') { link_name(written, f.size).unwrap_or_else(last) } else { written };
    (written != f.name && written.trim_start().starts_with(&f.name)).then(|| written.to_string())
}

/// Whether the name `name` that `suppaftp` read from a line of MLSD is the line's: all that
/// follows its facts ("; "), with no space in front (`readable`).
fn sure_mlsd(line: &str, name: &str) -> bool {
    line.trim_start().split_once("; ").is_some_and(|(_, written)| written == name) && readable(name)
}

/// A name with no space in front: LIST may give one without it, as another item's name. One with
/// a space at its end is read whole.
fn readable(name: &str) -> bool {
    !name.is_empty() && !name.starts_with(char::is_whitespace)
}

/// Whether a listing of MLSD may hold a link seen as a file: a file small enough to be one; with
/// `folders`, also one seen as a folder: any folder (a server that follows the link in MLSD gives
/// the folder it leads to, `type=dir`, audit 27/11 DS7).
pub(super) fn may_hide_links(items: &[Item], folders: bool) -> bool {
    items.iter().any(|f| !f.link && if f.dir { folders } else { f.size <= LINK_SIZE })
}

/// The items of MLSD that the LIST of the same folder (`list`) says are links, marked so, files
/// and folders. An item LIST does not show stays as MLSD gave it, but with `folders` (going down
/// the folders, `may_hide_links`) and a line of LIST not understood: then a folder of MLSD that
/// LIST does not show may be the link that line was, and is marked a link, not gone down (audit
/// 6/12 T.2: the deletion went down it and deleted what is in the folder it leads to). Only
/// then: a LIST without "-a" may leave out the hidden folders, real ones. The others LIST shows
/// as MLSD does are `listed`, where LIST shows them once and for sure. An item whose name LIST
/// shows twice, or not for sure, is not `sure`: which line is its own cannot be told. A small file
/// to which LIST gives another size is a link too: MLSD describes the link, LIST the file it leads
/// to (ProFTPD with `ShowSymlinks off`: 23/12, FTPLF).
pub(super) fn mark_links(items: &mut [Item], list: &str, folders: bool) {
    let (mut listed, unread) = read(list, false);
    spaces::by_names(&mut listed, items);
    // By name, in the order of LIST: every line looked at for every item took seconds in a folder of
    // tens of thousands of files (audit 24/12, T.1).
    let mut by_name: HashMap<&str, Vec<&Item>> = HashMap::with_capacity(listed.len());
    for l in &listed {
        by_name.entry(&l.name).or_default().push(l);
    }
    for f in items.iter_mut() {
        let lines = by_name.get(f.name.as_str()).map_or(&[][..], Vec::as_slice);
        #[cfg(test)]
        tests::LOOKED.with(|n| n.set(n.get() + lines.len()));
        let mut unsure = lines.iter().filter(|l| !l.sure).peekable();
        if unsure.peek().is_some() {
            f.sure = false;
            f.written = unsure.find_map(|l| l.written.clone());
        }
        if f.link {
            continue;
        }
        let unshown = folders && unread && f.dir && lines.is_empty();
        let resized = !f.dir && f.sized && f.size <= LINK_SIZE && lines.iter().any(|l| l.sure && !l.dir && l.size != f.size);
        if unshown || resized || lines.iter().any(|l| l.link) {
            log!("ftp: {:?} taken for a link (LIST), MLSD said a {}", f.name, if f.dir { "folder" } else { "file" });
            f.link = true;
        } else {
            f.listed = lines.iter().any(|l| l.dir == f.dir && l.sure);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// Lines of LIST that `mark_links` looked at for an item, on this thread.
        pub(super) static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// The folder of the L17 test of 2026-11-21, as the Storage Box (SFTPGo 2.7.5) lists it.
    const MLSD: &str = "Type=file;Size=482493;Modify=20261121082501; uno.jpg\r\nType=file;Size=1;Modify=20261121082504; self\r\nType=file;Size=570040;Modify=20261121082501; due.jpg\r\n";
    const LIST: &str = "-rw-r--r-- 1 ftp ftp       482493 Nov 21 08:25 uno.jpg\r\nLrwxrwxrwx 1 ftp ftp            1 Nov 21 08:25 self\r\n-rw-r--r-- 1 ftp ftp       570040 Nov 21 08:25 due.jpg\r\n";

    /// Go's "L" is a link, with no "-> where" after the name; the usual "l" still is.
    #[test]
    fn go_letter_for_a_link() {
        let link = parse("Lrwxrwxrwx 1 ftp ftp            1 Nov 21 08:25 self", false).unwrap();
        assert!(link.link && !link.dir);
        assert_eq!((link.name.as_str(), link.size), ("self", 1));
        let usual = parse("lrwxrwxrwx    1 me       users           1 Oct 30 09:10 again -> /loop", false).unwrap();
        assert!(usual.link);
        assert_eq!(usual.name, "again");
        // A name that starts with "L" is not touched.
        let file = parse("-rw-r--r-- 1 ftp ftp 10 Nov 21 08:25 Lrwxrwxrwx", false).unwrap();
        assert!(!file.link && file.name == "Lrwxrwxrwx");
        assert_eq!(parse("Lxyz", false), None);
        assert_eq!(parse("total 12", false), None);
        let dos = parse("10-19-20  03:19PM       <DIR>          pub", false).unwrap();
        assert!(dos.dir && dos.name == "pub");
    }

    /// The link of the L17 test: MLSD says a file of 1 byte, LIST says a link, and it is one.
    #[test]
    fn link_hidden_in_mlsd() {
        let mut found = items(MLSD, true);
        assert!(found.iter().all(|f| !f.link && !f.dir), "MLSD alone does not tell it: {found:?}");
        assert!(may_hide_links(&found, false));
        mark_links(&mut found, LIST, false);
        let links: Vec<&str> = found.iter().filter(|f| f.link).map(|f| f.name.as_str()).collect();
        assert_eq!(links, ["self"]);
        assert_eq!(found.len(), 3);
    }

    /// Only big files and folders: no LIST asked for.
    #[test]
    fn no_list_for_photos_and_folders() {
        let found = items("Type=file;Size=482493;Modify=20261121082501; uno.jpg\r\nType=dir;Size=0;Modify=20261121082501; sub\r\n", true);
        assert!(!may_hide_links(&found, false));
        assert!(may_hide_links(&items("Type=file;Size=4096;Modify=20261121082501; a.xmp\r\n", true), false));
    }

    /// Audit 27/11 DS7: going down the folders, a folder of MLSD may be a link (pyftpdlib follows
    /// it: `type=dir`); LIST says it is one, and it is marked so, still a folder.
    #[test]
    fn link_to_a_folder_hidden_in_mlsd() {
        let mut found = items("modify=20261203100000;perm=elcmdf;type=dir;unique=803g6; link\r\nmodify=20261203100000;perm=elcmdf;type=dir;unique=803g3; sub\r\n", true);
        assert!(!may_hide_links(&found, false) && may_hide_links(&found, true));
        mark_links(&mut found, "lrwxrwxrwx   1 me       users           7 Dec 03 10:00 link -> /target\r\ndrwxr-xr-x   2 me       users        4096 Dec 03 10:00 sub\r\n", true);
        let marked: Vec<(&str, bool, bool)> = found.iter().map(|f| (f.name.as_str(), f.dir, f.link)).collect();
        assert_eq!(marked, [("link", true, true), ("sub", true, false)]);
    }

    /// Audit 6/12 T.2: going down the folders, a LIST with a line not understood (the link's,
    /// with a date in another form): a folder of MLSD it does not show is taken for a link; one
    /// it shows is not, nor a file. "total" is understood; with every line read, a folder LIST
    /// leaves out (a hidden one, LIST without "-a") stays a folder; reading a folder does not
    /// take it for a link either.
    #[test]
    fn folder_left_out_of_a_list_not_understood() {
        let mlsd = "modify=20261203100000;perm=elcmdf;type=dir;unique=803g6; link\r\nmodify=20261203100000;perm=elcmdf;type=dir;unique=803g3; sub\r\nmodify=20261203100000;perm=elcmdf;type=dir;unique=803g4; .hidden\r\nmodify=20261203100000;perm=radfw;size=10;type=file;unique=803g5; a.jpg\r\n";
        let sub = "drwxr-xr-x   2 me       users        4096 Dec 03 10:00 sub\r\n";
        let unread = format!("total 12\r\n{sub}lrwxrwxrwx   1 me       users           7 2026-12-03 10:00 link -> /target\r\n");
        let links = |list: &str, folders: bool| {
            let mut found = items(mlsd, true);
            mark_links(&mut found, list, folders);
            found.into_iter().filter(|f| f.link).map(|f| f.name).collect::<Vec<_>>()
        };
        assert_eq!(links(&unread, true), ["link", ".hidden"]);
        assert!(links(&unread, false).is_empty());
        assert!(links(&format!("total 12\r\n{sub}"), true).is_empty());
    }

    /// Third round of the review of 19/12: a name is read for sure only as its line writes it,
    /// after the date (a time or a year) and one space, whole; spaces inside it are kept. Made-up
    /// lines.
    #[test]
    fn names_read_for_sure() {
        let at = "me       users        4096 Oct 30";
        for (line, name, sure) in [
            (format!("drwxr-xr-x    2 {at} 09:10 x"), "x", true),
            (format!("drwxr-xr-x    2 {at} 09:10  x"), "x", false),
            (format!("drwxr-xr-x    2 {at}  2025 x"), "x", true),
            (format!("drwxr-xr-x    2 {at}  2025  x"), "x", false),
            (format!("-rw-r--r--    1 {at} 09:10 a  b.jpg"), "a  b.jpg", true),
            (format!("-rw-r--r--    1 {at}  2025 a  b.jpg"), "a  b.jpg", true),
            (format!("drwxr-xr-x    2 {at} 09:10 x "), "x ", true),
            (format!("drwxr-xr-x    2 {at} 09:10 a -> b"), "a -> b", true),
            (format!("lrwxrwxrwx    1 {at} 09:10 x -> /target"), "x", true),
            (format!("lrwxrwxrwx    1 {at} 09:10  x -> /target"), "x", false),
            (format!("lrwxrwxrwx    1 {at} 09:10 a -> b -> /target"), "a", false),
            ("Lrwxrwxrwx 1 ftp ftp            1 Nov 21 08:25 self".to_string(), "self", true),
            ("Lrwxrwxrwx 1 ftp ftp            1 Nov 21 08:25 a -> b".to_string(), "a", false),
            ("10-19-20  03:19PM       <DIR>          pub".to_string(), "pub", false),
        ] {
            let found = items(&line, false);
            assert_eq!(found.iter().map(|f| (f.name.as_str(), f.sure)).collect::<Vec<_>>(), [(name, sure)], "{line:?}");
        }
        for (line, name, sure) in [("type=dir;unique=1; x", "x", true), ("type=dir;unique=1;  x", " x", false), ("type=dir;unique=1; a;x", "a;x", true), ("type=dir;unique=1; x ", "x ", true), ("type=dir;unique=1; a -> b", "a -> b", true)] {
            let found = items(line, true);
            assert_eq!(found.iter().map(|f| (f.name.as_str(), f.sure)).collect::<Vec<_>>(), [(name, sure)], "{line:?}");
        }
    }

    /// LISTLN: a name or a path with " -> " in it: the size of the link, the length in bytes of where it
    /// leads, tells which " -> " ends the name; where it tells none the name stays cut at the first, and
    /// not for sure. Only of a link: a file or a folder has its name whole, whatever its size. Made-up lines.
    #[test]
    fn a_link_name_told_by_its_size() {
        let at = |size: usize, text: &str| format!("    1 me       users {size:>11} Oct 30 09:10 {text}");
        for (text, size, name, sure) in [
            ("a -> b -> /target", 7, "a -> b", true),
            ("a -> b -> /target", 12, "a", true),
            ("a -> b -> /target", 1, "a", false),
            ("a -> b -> /target", 0, "a", false),
            ("a -> b -> /target", 4096, "a", false),
            ("a -> b -> c -> /t", 2, "a -> b -> c", true),
            ("a -> b -> c -> /t", 7, "a -> b", true),
            ("a -> -> b", 1, "a ->", true),
            ("a -> -> b", 4, "a", true),
            ("a -> -> b", 4096, "a", false),
            ("a -> b -> /però", 6, "a -> b", true),
            ("a -> b -> /però", 5, "a", false),
            (" a -> b -> /target", 7, "a -> b", false),
            // A letter that is not UTF-8, read as another: its bytes are not those counted.
            ("a -> b -> /x\u{FFFD}", 5, "a", false),
            ("x -> /target", 4096, "x", true),
        ] {
            for mode in ["lrwxrwxrwx", "lrwxrwxrwx+"] {
                let found = items(&format!("{mode}{}", at(size, text)), false);
                assert_eq!(found.iter().map(|f| (f.name.as_str(), f.link, f.sure)).collect::<Vec<_>>(), [(name, true, sure)], "{mode} {text:?}, {size}");
            }
        }
        for (mode, text, size) in [("-rw-r--r--", "a -> b", 1), ("-rw-r--r--", "a -> b -> target", 6), ("drwxr-xr-x", "a -> b -> target", 6)] {
            let found = items(&format!("{mode}{}", at(size, text)), false);
            assert!(matches!(&found[..], [f] if f.name == text && !f.link && f.sure), "{mode} {text}: {found:?}");
        }
        // The name to be said where it is not told (`Item::written`).
        let written = |size| items(&format!("lrwxrwxrwx{}", at(size, "a -> b -> /target")), false)[0].written.clone();
        assert_eq!((written(7), written(12), written(1)), (None, None, Some("a -> b".into())));
        // Beside the file `a`, by LIST alone and with MLSD.
        let both = |size| format!("-rw-r--r--{}\r\nlrwxrwxrwx{}\r\n", at(10, "a"), at(size, "a -> b -> /target"));
        let read = |size| items(&both(size), false).into_iter().map(|f| (f.name, f.sure)).collect::<Vec<_>>();
        assert_eq!(read(7), [("a".to_string(), true), ("a -> b".to_string(), true)]);
        assert_eq!(read(1), [("a".to_string(), false), ("a".to_string(), false)]);
        let mut found = items("type=file;size=10; a\r\ntype=OS.unix=symlink;size=7; a -> b\r\n", true);
        mark_links(&mut found, &both(7), false);
        let marked: Vec<_> = found.iter().map(|f| (f.name.as_str(), f.link, f.sure, f.listed)).collect();
        assert_eq!(marked, [("a", false, true, true), ("a -> b", true, true, false)]);
    }

    /// Two items read with one name are neither for sure; names that differ in capitals only are
    /// two names. An item of MLSD whose name LIST shows twice is not for sure either, nor `listed`.
    #[test]
    fn a_name_read_twice_is_not_sure() {
        let list = "drwxr-xr-x    2 me       users        4096 Oct 30 09:10  x\r\nlrwxrwxrwx    1 me       users           7 Oct 30 09:10 x -> /target\r\ndrwxr-xr-x    2 me       users        4096 Oct 30 09:10 X\r\n";
        let sure: Vec<(String, bool)> = items(list, false).into_iter().map(|f| (f.name, f.sure)).collect();
        assert_eq!(sure, [(" x".into(), false), ("x".into(), false), ("X".into(), true)]);
        let mut found = items("type=dir;unique=1; x\r\ntype=dir;unique=2; X\r\n", true);
        mark_links(&mut found, list, true);
        let marked: Vec<(&str, bool, bool)> = found.iter().map(|f| (f.name.as_str(), f.sure, f.listed)).collect();
        assert_eq!(marked, [("x", false, false), ("X", true, true)]);
    }

    /// `LIST -a` as vsftpd answers it, "." and ".." first: its items, hidden ones too; an answer
    /// with no "." (the option not understood) is told.
    #[test]
    fn list_all_needs_its_dot() {
        let hidden = "drwxr-xr-x    1 me       users          14 Dec 19 13:05 .EyeCanSee-trash\r\n";
        let dots = "drwxr-xr-x    1 me       users         114 Dec 19 13:05 .\r\ndrwxr-xr-x    1 me       users         114 Dec 19 13:05 ..\r\n";
        let answer = format!("{dots}{hidden}");
        let all = items(&answer, false);
        assert!(matches!(&all[..], [f] if f.name == ".EyeCanSee-trash" && f.dir && f.sure));
        assert!(dotted(&answer) && !dotted(hidden));
    }

    /// 23/12, FTPLF: a small file of MLSD with another size in LIST is a link (ProFTPD with
    /// `ShowSymlinks off`); not one with the same size, one too big for a link, or one to which
    /// MLSD gives no size.
    #[test]
    fn a_link_told_by_its_two_sizes() {
        let mlsd = "type=file;size=18; l.jpg\r\ntype=file;size=10; a.jpg\r\ntype=file;size=9000; big.jpg\r\ntype=file; none.jpg\r\n";
        let line = |size: u64, name: &str| format!("-rw-r--r--    1 me       users {size:>11} Oct 30 09:10 {name}\r\n");
        let mut found = items(mlsd, true);
        mark_links(&mut found, &[line(48, "l.jpg"), line(10, "a.jpg"), line(9001, "big.jpg"), line(5, "none.jpg")].concat(), false);
        assert_eq!(found.iter().map(|f| f.link).collect::<Vec<_>>(), [true, false, false, false]);
    }

    /// Audit 24/12, T.1: in a large folder each item is marked by the lines of its own name alone,
    /// wherever they are in LIST (here in the opposite order): links, links told by their size, names
    /// written twice, folders LIST does not show. The lines looked at are
    /// counted, not the time: every line for every item took seconds.
    #[test]
    fn a_large_folder_marked_by_name() {
        const N: usize = 20_000;
        let name = |n: usize| format!("made-up-{n:05}.jpg");
        let (mut mlsd, mut list) = (String::new(), Vec::new());
        for n in 0..N {
            let (kind, size) = if n % 8 == 4 { ("dir", 0) } else { ("file", 100) };
            mlsd += &format!("type={kind};size={size};modify=20260101000001; {}\r\n", name(n));
            let line = |mode: &str, size: usize, after: &str| format!("{mode}    1 me       users {size:>11} Oct 30 09:10 {}{after}\r\n", name(n));
            list.extend(match n % 8 {
                1 => vec![line("lrwxrwxrwx", 100, " -> /made-up")],
                2 => vec![line("-rw-r--r--", 5000, "")],
                3 => vec![line("-rw-r--r--", 100, ""), line("-rw-r--r--", 100, "")],
                4 => vec![],
                _ => vec![line("-rw-r--r--", 100, "")],
            });
        }
        list.reverse();
        LOOKED.set(0);
        let mut found = items(&mlsd, true);
        mark_links(&mut found, &(list.concat() + "a line not understood\r\n"), true);
        assert_eq!(found.len(), N);
        assert_eq!(LOOKED.take(), N, "lines of other names looked at");
        for (n, f) in found.iter().enumerate() {
            // Whether a link, sure of its name, shown by LIST as it is.
            let expected = match n % 8 {
                1 | 2 | 4 => (true, true, false),
                3 => (false, false, false),
                _ => (false, true, true),
            };
            assert_eq!((f.name.as_str(), (f.link, f.sure, f.listed)), (name(n).as_str(), expected), "{n}");
        }
    }

    /// 16/12, FTL: the `unique` of MLST as ProFTPD gives it (its value made up); a name with those
    /// words is not read.
    #[test]
    fn unique_of_mlst() {
        let line = " modify=20261216105439;perm=adfrw;size=5;type=file;unique=1FAKEUFAKE1;UNIX.mode=0644; /del/link/keep.txt";
        assert_eq!(unique(line).as_deref(), Some("1FAKEUFAKE1"));
        assert_eq!(unique(" modify=20261216105439;type=file; /unique=x;y.jpg"), None);
        assert_eq!(unique("no facts"), None);
    }

    /// Audit 27/11 DS7 (Q2): ProFTPD ("OS.unix=symlink", "OS.unix=slink:<where>") and Pure-FTPd
    /// ("OS.unix=slink:") write the type of a link so by default; `suppaftp` refused the line, and
    /// the link was not seen. It is read as a link; a name with those words is not touched.
    #[test]
    fn os_unix_link_lines_read_as_links() {
        for kind in ["OS.unix=symlink", "OS.unix=slink:/target", "OS.unix=slink:", "os.UNIX=SLINK:/a b"] {
            let line = format!("modify=20261203100000;size=7;type={kind};unique=803g24;UNIX.mode=0777; link");
            let f = parse(&line, true);
            assert!(f.as_ref().is_some_and(|f| f.link && !f.dir && f.name == "link"), "{kind}: {f:?}");
        }
        let file = parse("modify=20261203100000;size=10;type=file;unique=803g1; type=OS.unix=slink:x", true).unwrap();
        assert!(!file.link && !file.dir && file.name == "type=OS.unix=slink:x", "{file:?}");
        assert_eq!(parse("modify=20261203100000;type=OS.unix=chardev; tty", true), None);
    }

    /// 26/12, FTPBIT: an item with a special bit (setuid, setgid, sticky) has a `UNIX.mode` of five
    /// digits on ProFTPD, which `suppaftp` refuses: it was not listed. Read as with a mode of three
    /// or four, or with none.
    #[test]
    fn special_bits_of_mlsd_are_read() {
        for (kind, name, dir) in [("dir", "made-up", true), ("file", "made-up.jpg", false)] {
            let line = |mode: &str| format!("modify=20261226100000;perm=adfrw;size=10;type={kind};unique=803g1;{mode}UNIX.uid=1000; {name}");
            let without = items(&line(""), true);
            assert!(matches!(&without[..], [f] if f.name == name && f.dir == dir && f.size == 10 && f.sure && f.seconds() > Some(0)), "{without:?}");
            for fact in ["UNIX.mode", "unix.mode", "Unix.Mode"] {
                for mode in ["01777", "02775", "04755", "0755", "755"] {
                    assert_eq!(items(&line(&format!("{fact}={mode};")), true), without, "{fact}={mode}, {kind}");
                }
            }
        }
        assert!(matches!(&items("UNIX.mode=02775; made-up", true)[..], [f] if f.name == "made-up" && f.sure), "the only fact");
    }

    /// LIST writes the same bits as letters, which `suppaftp` reads.
    #[test]
    fn special_bits_of_list_are_read() {
        for mode in ["drwxrwxrwt", "drwxrwxrwT", "drwxrwsr-x", "drwxrwSr-x", "-rwsr-xr-x", "-rwSr--r--"] {
            let found = items(&format!("{mode}    2 me       users        4096 Oct 30 09:10 made-up"), false);
            assert!(matches!(&found[..], [f] if f.name == "made-up" && f.dir == mode.starts_with('d') && !f.link && f.sure), "{mode}: {found:?}");
        }
    }

    /// 26/12, FTPBIT: the facts end at the first "; ", as `suppaftp` and `fact` read them: a name
    /// with the words of a fact between two ";" stays as it is, and is no link.
    #[test]
    fn names_with_the_words_of_a_fact_are_kept() {
        for name in ["a;b.jpg", "a;UNIX.mode=01777;b.jpg", "unix.mode=01777", "a; unix.mode=0777; b.jpg", "a;type=OS.unix=symlink;b.jpg", "type=OS.unix=slink:x;b.jpg"] {
            for facts in ["type=file;size=10;UNIX.mode=04755;", "type=file;size=10;UNIX.mode=0644;"] {
                let found = items(&format!("{facts} {name}"), true);
                assert!(matches!(&found[..], [f] if f.name == name && !f.link && !f.dir && f.size == 10 && f.sure), "{facts} {name}: {found:?}");
            }
        }
        // A line with no facts is its name, whole.
        assert_eq!(items(" type=OS.unix=symlink;UNIX.mode=0777; x", true)[0].name, "type=OS.unix=symlink;UNIX.mode=0777; x");
    }

    /// 26/12, FTPLST: LIST of a server that runs `ls` puts a sign right after the permissions, "+"
    /// (an ACL), "." (SELinux) or "@" (macOS), which `suppaftp` refuses: the item was not listed.
    /// Read as without it, its name for sure or not (`Item::sure`) as before, Go's links too.
    #[test]
    fn signs_after_the_permissions_of_list() {
        let at = "2 me       users        4096 Oct 30 09:10";
        for (mode, name, read, link, sure) in [
            ("drwxr-xr-x", "made-up", "made-up", false, true),
            ("-rw-r--r--", "made-up.jpg", "made-up.jpg", false, true),
            ("drwxrwsr-t", "made-up", "made-up", false, true),
            ("lrwxrwxrwx", "made-up -> /target", "made-up", true, true),
            ("lrwxrwxrwx", "a -> b -> /target", "a", true, false),
            ("Lrwxrwxrwx", "made-up", "made-up", true, true),
            // Alone, with a space in front: `items` takes it for the server's, and never for sure.
            ("drwxr-xr-x", " made-up", "made-up", false, false),
        ] {
            let line = |sign: &str| format!("{mode}{sign} {at} {name}");
            let without = items(&line(""), false);
            assert!(matches!(&without[..], [f] if f.name == read && f.dir == mode.starts_with('d') && f.link == link && f.sure == sure && f.size == 4096), "{mode} {name}: {without:?}");
            for sign in ["+", ".", "@"] {
                assert_eq!(items(&line(sign), false), without, "{mode}{sign} {name}");
                // Before the spaces are told as well (`Item::front`).
                assert_eq!(super::read(&line(sign), false), super::read(&line(""), false), "{mode}{sign} {name}");
            }
        }
        // The name as the line writes it is still there to be said (`Item::written`).
        assert_eq!(items(&format!("drwxr-xr-x+ {at}  made-up"), false)[0].written.as_deref(), Some(" made-up"));
        // A folder beside a link whose name could be read as its own: neither for sure.
        let beside = items(&format!("drwxr-xr-x+ {at}  x\r\nlrwxrwxrwx. {at} x -> /target\r\n"), false);
        assert_eq!(beside.iter().map(|f| (f.name.as_str(), f.link, f.sure)).collect::<Vec<_>>(), [(" x", false, false), ("x", true, false)]);
    }

    /// 26/12, FTPLST: only one sign, right after the ten characters of the permissions, is left
    /// out: those of a name stay, and a line with anything else there is not read, as before.
    #[test]
    fn other_signs_of_list_are_kept() {
        let at = "2 me       users        4096 Oct 30 09:10";
        for name in ["a+b.jpg", "+", ".made-up", "@made-up.jpg", "a. b+ c@.jpg", "drwxr-xr-x+ x"] {
            for mode in ["-rw-r--r--", "-rw-r--r--+", "-rw-r--r--."] {
                let found = items(&format!("{mode} {at} {name}"), false);
                assert!(matches!(&found[..], [f] if f.name == name && f.sure && f.written.is_none()), "{mode} {name}: {found:?}");
            }
        }
        for mode in ["drwxr-xr-x++", "drwxr-xr-x*", "drwxr-xr-x +", "drwxr-xr+-x", "+drwxr-xr-x"] {
            assert_eq!(parse(&format!("{mode} {at} made-up"), false), None, "{mode}");
        }
    }
}
