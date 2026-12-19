//! The lines of a folder's listing (MLSD or LIST) as items, with the links told apart.
//!
//! A link can hide in MLSD: the server describes the link itself (its size is the length of the
//! path it holds) and MLSD has no standard word for a link, so SFTPGo, on a Hetzner Storage Box,
//! says "Type=file;Size=1" for a link to "." (2026-11-21). Its LIST says it, with the letter Go
//! gives a link: "Lrwxrwxrwx" (`io/fs`, `FileMode::String`: "L: symbolic link"; Go's "l" is
//! something else, exclusive use), which the parser of `suppaftp` knew only as "l". So when MLSD
//! shows a small file, one LIST of the same folder tells which items are links (`mark_links`).

use std::time::SystemTime;

use suppaftp::list::{File, ListParser};

/// A file of MLSD up to this size may be a link (the length of a path, at most `PATH_MAX` on
/// Linux): then the folder is listed again with LIST (`may_hide_links`).
const LINK_SIZE: u64 = 4096;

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
}

impl From<File> for Item {
    fn from(f: File) -> Self {
        Item { name: f.name().to_string(), dir: f.is_directory(), link: f.is_symlink(), size: f.size() as u64, modified: f.modified(), unique: None, sized: false, listed: false }
    }
}

/// A line of LIST as `suppaftp` reads it: a link with Go's letter ("Lrwxrwxrwx") as one with the
/// usual "l". Only an "L" followed by the nine letters of the permissions.
fn usual(line: &str) -> std::borrow::Cow<'_, str> {
    let perms = line.get(1..10).is_some_and(|p| p.chars().all(|c| "-rwxsStT".contains(c)));
    match line.strip_prefix('L') {
        Some(rest) if perms => format!("l{rest}").into(),
        _ => line.into(),
    }
}

/// A line of MLSD as `suppaftp` reads it: a link as ProFTPD ("type=OS.unix=symlink",
/// "type=OS.unix=slink:<where>") and Pure-FTPd ("type=OS.unix=slink:") write it by default, as
/// one with "type=link"; `suppaftp` refused the line, and the link was not seen (audit 27/11 DS7,
/// Q2). Only the facts, before the last ";" (the name, as `suppaftp` reads it), are looked at.
fn usual_mlsd(line: &str) -> std::borrow::Cow<'_, str> {
    let is_link = |fact: &str| {
        let fact = fact.to_ascii_lowercase();
        fact == "type=os.unix=symlink" || fact.starts_with("type=os.unix=slink:")
    };
    match line.rsplit_once(';') {
        Some((facts, name)) if facts.split(';').any(is_link) => {
            let facts: Vec<&str> = facts.split(';').map(|f| if is_link(f) { "type=link" } else { f }).collect();
            format!("{};{name}", facts.join(";")).into()
        }
        _ => line.into(),
    }
}

/// A listed item: a line of MLSD, or of LIST (Unix or DOS). A line that cannot be read is
/// written in the log (it was dropped without a word). Not LIST as `File::from_str` reads it:
/// that ends with the reader of MLSD, which takes any text for a file ("total 12" too).
pub(super) fn parse(line: &str, mlsd: bool) -> Option<Item> {
    let f = match mlsd {
        true => ListParser::parse_mlsd(&usual_mlsd(line)).ok(),
        false => ListParser::parse_posix(&usual(line)).or_else(|_| ListParser::parse_dos(line)).ok(),
    };
    if f.is_none() {
        log!("ftp: listed line not understood, left out: {line:?}");
    }
    f.map(Item::from)
}

/// The `unique` fact of a line of MLST or MLSD (its facts end at the first "; ", before the name).
pub(super) fn unique(line: &str) -> Option<String> {
    Some(fact(line, "unique")?.to_string()).filter(|u| !u.is_empty())
}

/// The fact `key` of a line of MLST or MLSD, its name in any capitals.
fn fact<'a>(line: &'a str, key: &str) -> Option<&'a str> {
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

/// The items of a listing's text, "." and ".." left out.
pub(super) fn items(text: &str, mlsd: bool) -> Vec<Item> {
    read(text, mlsd).0
}

/// `items`, and whether a line was not understood ("total 12", which LIST of `ls -l` starts
/// with, is no item, and is understood).
fn read(text: &str, mlsd: bool) -> (Vec<Item>, bool) {
    let mut unread = false;
    let lines = text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.is_empty());
    let found = lines.filter_map(|l| {
        let f = parse(l, mlsd).map(|f| if mlsd { Item { unique: unique(l), sized: fact(l, "size").is_some(), ..f } } else { Item { listed: true, ..f } });
        unread |= f.is_none() && !l.strip_prefix("total ").is_some_and(|n| n.trim().parse::<u64>().is_ok());
        f
    });
    let found = found.filter(|f| f.name != "." && f.name != "..").collect();
    (found, unread)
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
/// as MLSD does are `listed`.
pub(super) fn mark_links(items: &mut [Item], list: &str, folders: bool) {
    let (listed, unread) = read(list, false);
    let unsure = |f: &Item| folders && unread && f.dir && !listed.iter().any(|l| l.name == f.name);
    let link = |f: &Item| listed.iter().any(|l| l.link && l.name == f.name) || unsure(f);
    for f in items.iter_mut().filter(|f| !f.link) {
        if link(f) {
            log!("ftp: {:?} taken for a link (LIST), MLSD said a {}", f.name, if f.dir { "folder" } else { "file" });
            f.link = true;
        } else {
            f.listed = listed.iter().any(|l| l.name == f.name && l.dir == f.dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// 16/12, FTL: the `unique` of MLST as ProFTPD gives it; a name with those words is not read.
    #[test]
    fn unique_of_mlst() {
        let line = " modify=20261216105439;perm=adfrw;size=5;type=file;unique=100000U302993D;UNIX.mode=0644; /del/link/keep.txt";
        assert_eq!(unique(line).as_deref(), Some("100000U302993D"));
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
}
