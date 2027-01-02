//! What goes down the folders of a server: deleting a folder with everything inside it, and
//! `walk`, everything below a folder.
//!
//! A server may show a link to a folder as the folder itself, in MLSD and in LIST alike (ProFTPD
//! with `ShowSymlinks off`, 16/12, FTL). Going down it, a deletion deleted the files of the folder
//! it leads to, and a copy brought them, again and again for a link to a folder above. Such a link
//! is told without touching it where MLSD gives the `unique` facts (19/12, FCU, seen on ProFTPD
//! 1.3.8): the ".." of a folder reached through a link is the folder above the one it leads to,
//! not the folder it was listed in (`link_by_dots`); a link to the folder itself, to one above or
//! to one walked already has the `unique` of a folder seen; of a folder and a link to it side by
//! side, only the link has a `size` fact (`by_unique`). The folder chosen itself is told so too,
//! by the listing of the folder that holds it (`told_in`): a link to a folder beside it has the
//! ".." of a real one (first fault of the review of 19/12: deleted, it emptied that folder).
//! Without those lines, a folder is told by LIST on the servers whose LIST writes every link as
//! one (`lists_links`: vsftpd, pyftpdlib, SFTPGo, seen in podman and on a Storage Box, 19/12).
//! Where the listings tell nothing the server itself is asked for what those lines would say, on
//! the servers where its answers are sure (`asked.rs`: a Synology NAS, SYNFTP, 26/12). Elsewhere
//! nothing is deleted (`Folder`). vsftpd with its
//! default leaves the names that begin with a dot out of LIST, `.EyeCanSee-trash` too: such a
//! folder is told by `LIST -a` of the folder holding it (`Server::told`). A name not read for sure
//! (`Item::sure`: a space in front, a " -> " its size does not tell, twice in a listing) is never told: a
//! deletion that meets one stops (third round of the review of 19/12: a folder " x" beside a link
//! "x", read as a second "x", sent the deletion down the link).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use suppaftp::types::Response;
use suppaftp::{FtpError, Status};

use super::asked::alone;
use super::listing::{self, Dots, Item};
use super::{Conn, Server, abs, after, error, stopped, waited};
use crate::source::{Error, NOT_FOUND, name, parent};

/// A folder of a listing told by `unique` (`by_unique`): a link for sure, or one that cannot be
/// told from a link; or by LIST, on a server that lists every link as one (`told_by`): a folder.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Told {
    Link,
    Unsure,
    Real,
}

/// Whether the greeting of a server (`welcome`, its line 220) names one whose LIST writes every
/// link as one, as `lstat` sees it, with no setting that hides them: vsftpd ("(vsFTPd 3.0.5)",
/// no MLSD), pyftpdlib ("pyftpdlib 1.5.10 ready.", whose MLSD calls a link to a folder a
/// folder) and SFTPGo ("SFTPGo_2.7.5", a Hetzner Storage Box, whose MLSD calls it a file). Seen
/// on each, 19/12. Not ProFTPD, which hides them with `ShowSymlinks off` (its lines "." and ".."
/// tell them, `link_by_dots`), nor a server not known: its LIST may show a link as a folder.
pub(super) fn lists_links(welcome: &str) -> bool {
    let welcome = welcome.to_ascii_lowercase();
    ["vsftpd", "pyftpdlib", "sftpgo"].iter().any(|name| welcome.contains(name))
}

/// What a folder listed as a folder is, told without touching it (`folder`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Folder {
    Real,
    Link,
    /// Not told: no lines "." and "..", a server not known to list every link as one
    /// (`lists_links`), and no sure answer to what it is asked (`asked.rs`). DELE told it before
    /// (it takes a link away, and a server refuses it for a folder), but that no server ever
    /// deletes a folder with what is in it on DELE cannot be shown (B2C, Piero 19/12): nothing
    /// goes, and the deletion stops (`Found::untold`).
    Unknown,
}

/// A folder as the listing of the folder holding it tells it (`Server::told`).
#[derive(Default)]
struct Found {
    told: Option<Told>,
    /// Where its name is not read for sure, the one that can be mistaken for it, or it for that
    /// one (`stopped::odd_name`).
    odd: Option<String>,
    /// The `unique` that listing gives it, where no other item there has it (`asked::alone`).
    unique: Option<String>,
}

impl Found {
    /// What a deletion or the end of a move says of the folder `dir`, not told from a link
    /// (`Folder::Unknown`): the name that keeps it from being told, or that it may be one.
    fn untold(&self, dir: &str) -> Error {
        self.odd.as_ref().map_or_else(|| stopped::by_folder(dir), |odd| stopped::by_name(&parent(dir), odd))
    }
}

/// Whether the folder whose listing gave `dots`, found in the folder whose `unique` is `above`,
/// is a link to a folder: its ".." is not that folder, or it is that folder itself. `None`: it
/// cannot be told (no `unique`, no ".." line, or `above` not known).
pub(super) fn link_by_dots(dots: &Dots, above: Option<&str>) -> Option<bool> {
    let above = above?;
    Some(dots.above.as_deref()? != above || dots.here.as_deref() == Some(above))
}

/// What a folder is (`Folder`), from what the listing of the folder holding it told (`told`), its
/// own ".." and "." (`dots`) and the `unique` of the folder holding it (`above`).
fn folder(told: Option<Told>, dots: &Dots, above: Option<&str>) -> Folder {
    match (told, link_by_dots(dots, above)) {
        (Some(Told::Link), _) | (_, Some(true)) => Folder::Link,
        (None | Some(Told::Real), Some(false)) | (Some(Told::Real), None) => Folder::Real,
        _ => Folder::Unknown,
    }
}

/// What a listing tells of its item `f`, a folder: a link it lists as one, a folder as
/// `by_unique` (`by`) tells it, or a folder that LIST showed as one where the server lists every
/// link as one (`lists`, `lists_links`). One whose name is not read for sure is `Unsure`.
fn told_by(f: &Item, by: &HashMap<&str, Told>, lists: bool) -> Option<Told> {
    if !f.sure {
        return Some(Told::Unsure);
    }
    if f.link {
        return Some(Told::Link);
    }
    by.get(f.name.as_str()).copied().or((lists && f.listed).then_some(Told::Real))
}

/// What the listing of a folder (`items`, `dots`) tells of its folder `name` (`told_by`): the only
/// item of that name, byte for byte; two are `Unsure`.
fn told_in(items: &[Item], dots: &Dots, name: &str, lists: bool) -> Option<Told> {
    let seen = dots.here.iter().cloned().collect();
    let by = by_unique(items, &seen);
    let mut named = items.iter().filter(|f| f.name == name);
    match (named.next(), named.next()) {
        (Some(f), None) => told_by(f, &by, lists),
        (None, _) => None,
        _ => Some(Told::Unsure),
    }
}

/// The name that keeps the item `name` of a listing (`items`) from being told (`stopped::odd_name`):
/// its own, or one that differs in the spaces in front alone.
fn odd_beside(items: &[Item], name: &str) -> Option<String> {
    stopped::odd_name(items.iter().filter(|f| f.name.trim_start() == name.trim_start()))
}

/// What the answer to `LIST -a` of a folder (`items`) tells of its item `name`: a folder or a link,
/// on its only line, read for sure; otherwise only the name that keeps it from being told.
fn told_hidden(items: &[Item], name: &str) -> Found {
    let mut named = items.iter().filter(|f| f.name == name);
    let odd = odd_beside(items, name);
    let told = match (named.next(), named.next()) {
        (Some(f), None) if f.sure && f.link => Some(Told::Link),
        (Some(f), None) if f.sure && f.dir => Some(Told::Real),
        _ => None,
    };
    Found { told, odd, unique: None }
}

/// The folders of a listing (`items`) told by their `unique`: one with the `unique` of a folder of
/// `seen` (the folder listed, one above it, one walked already) is a link; of two or more with one
/// `unique` (a folder and links to it side by side), those with a `size` fact are links when one
/// alone has none, and every one of them is unsure otherwise. The others are not here.
fn by_unique<'a>(items: &'a [Item], seen: &HashSet<String>) -> HashMap<&'a str, Told> {
    let folders = || items.iter().filter(|f| f.dir && !f.link).filter_map(|f| Some((f, f.unique.as_deref()?)));
    // For each `unique`: how many folders have it, and how many of them have no `size` fact.
    let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
    for (f, u) in folders() {
        let c = counts.entry(u).or_default();
        c.0 += 1;
        c.1 += usize::from(!f.sized);
    }
    let mut told = HashMap::new();
    for (f, u) in folders() {
        let (all, bare) = counts[u];
        let t = match () {
            _ if seen.contains(u) => Told::Link,
            _ if all < 2 => continue,
            _ if bare == 1 && !f.sized => continue,
            _ if bare == 1 => Told::Link,
            _ => Told::Unsure,
        };
        told.insert(f.name.as_str(), t);
    }
    told
}

/// A folder being looked through for a deletion (`Server::steps`).
struct Level {
    path: String,
    /// Its `unique`, for the folders in it.
    here: Option<String>,
    /// What is left of its listing: each name, a folder with what the listing tells of it.
    left: std::vec::IntoIter<(String, Option<Found>)>,
}

/// An item to delete, by its path (`Server::steps`).
enum Step {
    File(String),
    /// A link listed as a folder ("/" at its end).
    Link(String),
    /// A folder, once what is in it went.
    Folder(String),
}

/// The first folder of a deletion that could not go (`Server::remove_emptied`), and whether the server says that it
/// holds something.
type Stays = std::sync::Mutex<Option<(String, bool)>>;

/// A folder that stays in a trash, holding what the server does not show: its path in it.
const STAYS: &str = "error-trash-folder-stays";

/// So the trash itself, with nothing else left in it.
const TRASH_STAYS: &str = "error-trash-stays";

/// So a folder that is not in a trash, the rest of it deleted: its path from the folder chosen.
const FOLDER_STAYS: &str = "error-folder-stays";

/// So a folder that the server refuses to remove without saying why.
const NO_REASON: &str = "error-delete-no-reason";

/// Whether a folder is refused because it is not empty, in the words of the system that the servers pass on. vsftpd gives no
/// reason at all.
fn not_empty(r: &Response) -> bool {
    String::from_utf8_lossy(&r.body).to_lowercase().contains("not empty")
}

/// The error of the folder `dir` that stays (`Server::remove_emptied`) of the deletion of `top`, in a
/// trash or not; not said to hold something (`full`), it is refused for a reason not known (FTPDETTO).
fn stayed(top: &str, (dir, full): (&str, bool)) -> Error {
    if !full {
        return (NO_REASON, dir.to_string());
    }
    let dir = dir.trim_end_matches('/');
    let mut parts = dir.split('/');
    if !parts.any(|name| name == crate::source::TRASH_DIR) {
        return (FOLDER_STAYS, dir.strip_prefix(&parent(top)).unwrap_or(dir).to_string());
    }
    match parts.collect::<Vec<_>>().join("/") {
        below if below.is_empty() => (TRASH_STAYS, below),
        below => (STAYS, below),
    }
}

impl Server {
    /// Deletes a file, or a folder with everything inside it. Not a file whose name the last listing of
    /// its folder gave to a link too (`saw_twice`): which of the two was chosen cannot be told.
    pub async fn delete(&self, path: &str) -> Result<(), Error> {
        if !path.ends_with('/') {
            let odd = self.twice.lock().unwrap().get(path).cloned();
            if let Some(odd) = odd {
                return Err(stopped::by_name(&parent(path), &odd));
            }
            return self.remove(path, false).await;
        }
        self.delete_but(path, &[]).await.map(|_| ())
    }

    /// Deletes a folder with everything inside it but the items `kept` (paths as `walk` gives
    /// them: the links to folders a move left out, #183) and the folders that hold one; whether
    /// the folder went. A link to a folder the server shows as a folder: only the link goes. The
    /// folder holding `path` listed first, to tell it (`told_in`). The links that lead nowhere go too
    /// (`remove_emptied`; FTPRB, 23/12, FTPDEL). A folder that cannot go because it holds what no
    /// listing shows stays, the rest goes, and the first such folder is the error (`stayed`).
    pub async fn delete_but(&self, path: &str, kept: &[String]) -> Result<bool, Error> {
        let (items, dots) = self.entries_below(&parent(path)).await?;
        let found = self.told(&items, &dots, path).await;
        let stays = Stays::default();
        let went = self.delete_below(path, kept, dots.here.as_deref(), found, &stays).await?;
        stays.into_inner().unwrap().map_or(Ok(went), |(dir, full)| Err(stayed(path, (&dir, full))))
    }

    /// What the listing of the folder holding `dir` (`items`, `dots`) tells of it (`told_in`). A
    /// name that begins with a dot and that this listing leaves out, on a server that lists every
    /// link as one (vsftpd with its default hides such names from LIST, `.EyeCanSee-trash` too):
    /// what `LIST -a` of that folder tells (`told_hidden`; seen on vsftpd 3.0.3 in podman, 19/12);
    /// nothing where it is refused.
    async fn told(&self, items: &[Item], dots: &Dots, dir: &str) -> Found {
        let (up, name, lists) = (parent(dir), name(dir), self.lists_links());
        let told = told_in(items, dots, name, lists);
        if told.is_some() || !lists || !name.starts_with('.') || items.iter().any(|f| f.name == name) {
            return Found { told, odd: odd_beside(items, name), unique: alone(items).get(name).map(|u| u.to_string()) };
        }
        match self.list_all(&up).await {
            Ok(items) => told_hidden(&items.unwrap_or_default(), name),
            Err(e) => {
                log!("ftp: LIST -a of {up:?} failed: {e:?}");
                Found::default()
            }
        }
    }

    /// The items of `LIST -a` of `dir`, hidden ones too; `None` where the option is not understood
    /// (`listing::dotted`).
    async fn list_all(&self, dir: &str) -> Result<Option<Vec<Item>>, Error> {
        let list = with!(self, dir, transfer |c| self.listing(&mut c.s, "LIST -a", dir).await)?;
        if !listing::dotted(&list) {
            return Ok(None);
        }
        self.read_list(dir, &list).await.map(Some)
    }

    /// The items of LIST of `dir`, links shown as LIST shows them (`listing`).
    async fn list_only(&self, dir: &str) -> Result<Vec<Item>, Error> {
        let list = with!(self, dir, transfer |c| self.listing(&mut c.s, "LIST", dir).await)?;
        self.read_list(dir, &list).await
    }

    /// Whether this server lists every link as one (`lists_links`), known from its greeting once
    /// connected.
    fn lists_links(&self) -> bool {
        self.lists_links.load(Ordering::Relaxed)
    }

    /// What the folder `dir` is (`folder`), with its `unique` for what is below it: from `found`,
    /// its lines "." and ".." (`dots`) and the `unique` of the folder holding it (`above`); where
    /// none of them tells and there are no such lines, a real one if the server says so (`asked`).
    async fn told_or_asked(&self, dir: &str, found: &Found, dots: &Dots, above: Option<&str>) -> Result<(Folder, Option<String>), Error> {
        let what = folder(found.told, dots, above);
        if what == Folder::Unknown
            && found.told.is_none()
            && found.odd.is_none()
            && *dots == Dots::default()
            && let Some(here) = self.asked(dir, found.unique.as_deref(), above).await?
        {
            return Ok((Folder::Real, Some(here)));
        }
        Ok((what, dots.here.clone()))
    }

    /// `delete_but` of `top`, found in the folder whose `unique` is `above`; `found`: what the
    /// listing of that folder told of it (`told`); `stays`: the first folder that stayed.
    /// Everything is listed before anything goes: what stops the listing (too deep, a name not sure, no
    /// answer) leaves the folder whole, not half deleted (reading again of 30/12, R09.1).
    async fn delete_below(&self, top: &str, kept: &[String], above: Option<&str>, found: Found, stays: &Stays) -> Result<bool, Error> {
        let (steps, mut holding) = self.steps(top, kept, above, found).await?;
        for step in steps {
            let path = match step {
                Step::File(path) => {
                    self.remove(&path, false).await?;
                    continue;
                }
                Step::Link(path) => {
                    self.remove_link(&path).await?;
                    continue;
                }
                Step::Folder(path) => path,
            };
            if holding.contains(&path) || !self.remove_emptied(&path, stays).await? {
                if path == top {
                    return Ok(false);
                }
                holding.insert(parent(&path));
            }
        }
        Ok(true)
    }

    /// What `delete_below` deletes, in its order (a folder whole, itself last, before the item after
    /// it), and the folders that hold an item of `kept`. The folders open from `top` down are kept in
    /// a list, not in calls one inside another, which ended the stack of the thread before `MAX_DEPTH`
    /// (audit 30/12 T30c.2).
    async fn steps(&self, top: &str, kept: &[String], above: Option<&str>, found: Found) -> Result<(Vec<Step>, HashSet<String>), Error> {
        let (mut steps, mut holding) = (Vec::new(), HashSet::new());
        let Some(first) = self.go_down(top, top.to_string(), above, found).await? else { return Ok((vec![Step::Link(top.to_string())], holding)) };
        let mut open = vec![first];
        while let Some(at) = open.last_mut() {
            let Some((name, folder)) = at.left.next() else {
                steps.extend(open.pop().map(|at| Step::Folder(at.path)));
                continue;
            };
            let child = format!("{}{name}", at.path);
            if kept.contains(&child) {
                holding.insert(at.path.clone());
            } else if let Some(found) = folder {
                let child = format!("{child}/");
                match self.go_down(top, child.clone(), at.here.as_deref(), found).await? {
                    Some(below) => open.push(below),
                    None => steps.push(Step::Link(child)),
                }
            } else {
                steps.push(Step::File(child));
            }
        }
        Ok((steps, holding))
    }

    /// The folder `path` of a deletion (`steps`), `top` or one below it, told from a link and
    /// listed; `None`: a link. No deeper than a copy goes (`source::too_deep`), as a hostile
    /// server could tell of folders without an end.
    async fn go_down(&self, top: &str, path: String, above: Option<&str>, found: Found) -> Result<Option<Level>, Error> {
        crate::source::too_deep(top, &path)?;
        if found.told == Some(Told::Link) {
            return Ok(None);
        }
        let (items, dots) = self.entries_below(&path).await?;
        let (what, here) = self.told_or_asked(&path, &found, &dots, above).await?;
        match what {
            Folder::Real => {}
            Folder::Link => return Ok(None),
            Folder::Unknown => return Err(found.untold(&path)),
        }
        // An item whose name is not read for sure: its path may be another item's, a link's.
        if let Some(f) = items.iter().find(|f| !f.sure) {
            return Err(stopped::by_name(&path, &stopped::odd_name(items.iter()).unwrap_or_else(|| f.name.clone())));
        }
        let seen = dots.here.iter().cloned().collect();
        let (by, alone, lists) = (by_unique(&items, &seen), alone(&items), self.lists_links());
        // A symlink is removed, never followed.
        let folder = |f: &Item| (f.dir && !f.link).then(|| Found { told: told_by(f, &by, lists), odd: None, unique: alone.get(f.name.as_str()).map(|u| u.to_string()) });
        let left: Vec<_> = items.iter().map(|f| (f.name.clone(), folder(f))).collect();
        Ok(Some(Level { path, here, left: left.into_iter() }))
    }

    /// The folder `path` of a deletion, everything its listing showed gone, removed;
    /// whether it went. Refused, it holds what that listing left out: a link that leads nowhere
    /// (ProFTPD never has one in MLSD; one put in the trash with its folder, relative, breaks
    /// there). Those that LIST shows go (DELE takes the link, never what it leads to) and it is
    /// tried again. Still refused (with `ShowSymlinks off` no listing shows them), it stays, the
    /// first of them in `stays`, and the deletion goes on. Refused because it is no longer there, it went.
    async fn remove_emptied(&self, path: &str, stays: &Stays) -> Result<bool, Error> {
        match self.remove_dir(path).await {
            Ok(()) => return Ok(true),
            Err((NOT_FOUND, _)) if !self.still_there(path).await? => return Ok(true),
            Err((NOT_FOUND, _)) => {}
            Err(e) => return Err(e),
        }
        for link in self.links_to_nothing(path).await? {
            log!("ftp: {link:?}, a link that leads nowhere, in a folder being deleted: removed");
            match self.remove(&link, false).await {
                // Not in `path`: ProFTPD reads its name as a pattern ("Foto [2024]"), and lists others.
                Ok(()) | Err((NOT_FOUND, _)) => {}
                Err(e) => return Err(e),
            }
        }
        let refused = with!(self, path, |c| match c.s.rmdir(abs(path)).await {
            Err(FtpError::UnexpectedResponse(r)) if r.status == Status::FileUnavailable && not_empty(&r) => Ok(true),
            r => r.map(|()| false),
        });
        let full = match refused {
            Ok(false) => return Ok(true),
            Ok(true) => true,
            Err((NOT_FOUND, _)) => false,
            Err(e) => return Err(e),
        };
        if !self.still_there(path).await? {
            return Ok(true);
        }
        log!("ftp: {path:?} stays: {}", if full { "not empty, and no listing shows what it holds" } else { "refused, with no reason" });
        stays.lock().unwrap().get_or_insert_with(|| (path.to_string(), full));
        Ok(false)
    }

    /// Whether the folder `path` is there: the server enters it, or the folder holding it lists its name.
    async fn still_there(&self, path: &str) -> Result<bool, Error> {
        Ok(self.told_dir(path).await? || self.names(&parent(path)).await?.contains(name(path)))
    }

    /// The links of `dir` that LIST shows, hidden ones too where it has `-a`, and that lead
    /// nowhere: the server finds neither a folder there (CWD) nor a file (SIZE). Only those whose
    /// name is read for sure.
    async fn links_to_nothing(&self, dir: &str) -> Result<Vec<String>, Error> {
        let items = match self.list_all(dir).await.ok().flatten() {
            Some(items) => items,
            None => self.list_only(dir).await?,
        };
        let mut links = Vec::new();
        for f in items.iter().filter(|f| f.link && f.sure) {
            let path = format!("{dir}{}", f.name);
            if self.check_dir(&path).await.is_err_and(|e| e.0 == NOT_FOUND) && self.size(&path).await.is_err_and(|e| e.0 == NOT_FOUND) {
                links.push(path);
            }
        }
        Ok(links)
    }

    /// The link to a folder `dir`, shown as a folder, removed (DELE): what it leads to is not
    /// touched. A refusal stops here.
    async fn remove_link(&self, dir: &str) -> Result<(), Error> {
        log!("ftp: {dir:?} is a link, listed as a folder: removed, what it leads to not touched");
        self.remove(dir, false).await
    }

    /// Tells the folders of a move's originals, and those of Duplicates, from links (`Teller`).
    pub(crate) fn teller(&self) -> Teller<'_> {
        Teller { server: self, listed: HashMap::new(), real: HashMap::new() }
    }

    /// The links to folders in `dir` that its listing shows as links (`dir` and their names, "/" at
    /// the end): where the move of a folder onto `dir` writes through one, it may lead into the
    /// folder moved (`transfer::originals`, FCU, 19/12).
    pub(crate) async fn folder_links(&self, dir: &str) -> Result<Vec<String>, Error> {
        let mut links = Vec::new();
        for f in self.entries(dir).await?.into_iter().filter(|f| f.link) {
            let path = format!("{dir}{}", f.name);
            if self.entry_is_dir(&path, &f).await? {
                links.push(format!("{path}/"));
            }
        }
        Ok(links)
    }

    /// Removes an empty folder; the server refuses one that is not.
    pub async fn remove_dir(&self, path: &str) -> Result<(), Error> {
        self.remove(path, true).await
    }

    /// The size of a file to copy whole: of a link the size of the file it leads to, asked (SIZE),
    /// an error where the server does not say it. Asked too for one so small that it could be a
    /// link and that LIST did not show (a hidden name): there an answer refused leaves the size
    /// of the listing. The error outside: no answer came (`told_dir`).
    async fn whole_size(&self, path: &str, f: &Item) -> Result<Result<u64, Error>, Error> {
        if !f.link && (f.listed || f.size > listing::LINK_SIZE) {
            return Ok(Ok(f.size));
        }
        Ok(self.told_size(path).await?.or_else(|e| if f.link { Err(e) } else { Ok(f.size) }))
    }

    /// Everything below a folder, hidden items and EyeCanSee's trash folders too
    /// (`transfer::place`), folders before what they contain: path and size (folders end in "/",
    /// size 0).
    /// A link to a folder is left out, not gone down (nor do `cp -r` and rsync): FTP cannot tell
    /// where it leads, and one to the folder itself or to a folder above brought the same files
    /// again and again (#183). So too one the server shows as a folder, where it can be told, and
    /// one that cannot be told from the folder it leads to (`by_unique`).
    pub async fn walk(&self, dir: &str, p: &crate::transfer::Progress) -> Result<Vec<(String, u64)>, Error> {
        let mut found = Vec::new();
        // The `unique` of the folders walked.
        let mut seen = HashSet::new();
        // A folder to list, with the `unique` of the folder it was found in (`None`: `dir`).
        let mut todo: Vec<(String, Option<Option<String>>)> = vec![(dir.to_string(), None)];
        while let Some((d, above)) = todo.pop() {
            if p.cancel.load(Ordering::Relaxed) {
                return Err(("error-cancelled", String::new()));
            }
            crate::source::too_deep(dir, &d)?;
            *p.current.lock().unwrap() = d.clone();
            let (items, dots) = self.entries_below(&d).await?;
            if let Some(above) = above {
                let walked = dots.here.as_ref().is_some_and(|h| seen.contains(h));
                if walked || link_by_dots(&dots, above.as_deref()) == Some(true) {
                    left_out(p, &d);
                    continue;
                }
                found.push((d.clone(), 0));
                p.found.fetch_add(1, Ordering::Relaxed);
            }
            seen.extend(dots.here.clone());
            let told = by_unique(&items, &seen);
            for f in &items {
                let path = format!("{d}{}", f.name);
                if self.entry_is_dir(&path, f).await? {
                    if f.link || told.contains_key(f.name.as_str()) {
                        left_out(p, &path);
                    } else {
                        todo.push((format!("{path}/"), Some(dots.here.clone())));
                    }
                } else {
                    if let Some(date) = f.seconds() {
                        p.dates.saw(&path, &date.to_string());
                        // Of MLSD alone, as MLST has it: LIST gives the minute or the day.
                        if f.sized && !f.link {
                            p.last.dated(&path, date);
                        }
                    }
                    match self.whole_size(&path, f).await? {
                        Ok(size) => found.push((path, size)),
                        // Never copied by the size of the link: it could be cut there without a
                        // word, and a move would then delete the link (23/12, FTPLF).
                        Err(e) => {
                            log!("ftp: {path:?} left out of the walk, the size of its file not known: {e:?}");
                            p.failed.lock().unwrap().push((path, e));
                        }
                    }
                    p.found.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found)
    }
}

/// The link to a folder `path` left out of a walk, named at the end (`Progress::links_skipped`).
fn left_out(p: &crate::transfer::Progress, path: &str) {
    let path = path.trim_end_matches('/');
    log!("ftp: {path:?} left out of the walk: a link to a folder");
    p.links_skipped.lock().unwrap().push(path.to_string());
}

/// The folders of a move's originals told from links, from the top down (`transfer::originals`),
/// and the folders Duplicates goes down (`duplicates::collect`, FTPDUP), as a deletion tells them:
/// each folder by the listing of the folder holding it (`told_in`) and by its own (`folder`), each
/// listing kept for the folders below it.
pub(crate) struct Teller<'a> {
    server: &'a Server,
    /// The listings read, by folder.
    listed: HashMap<String, (Vec<Item>, Dots)>,
    /// The `unique` of the folders told, by folder (`Server::told_or_asked`).
    real: HashMap<String, String>,
}

impl Teller<'_> {
    /// `dir`, listed as a folder, removed if it is a link to a folder: whether it went, so it was
    /// one. An error where it cannot be told (`is_link`): then nothing below it goes.
    pub(crate) async fn link_gone(&mut self, dir: &str) -> Result<bool, Error> {
        if !self.is_link(dir).await? {
            return Ok(false);
        }
        self.server.remove_link(dir).await.map(|()| true)
    }

    /// Whether `dir`, listed as a folder, is a link to a folder, told without touching it. An
    /// error where it cannot be told (`Folder::Unknown`, a listing that fails).
    pub(crate) async fn is_link(&mut self, dir: &str) -> Result<bool, Error> {
        let up = parent(dir);
        if !self.listed.contains_key(&up) {
            let listing = self.server.entries_below(&up).await?;
            self.listed.insert(up.clone(), listing);
        }
        let (items, dots) = &self.listed[&up];
        let (found, above) = (self.server.told(items, dots, dir).await, dots.here.clone().or_else(|| self.real.get(&up).cloned()));
        if found.told == Some(Told::Link) {
            return Ok(true);
        }
        let (items, dots) = self.server.entries_below(dir).await?;
        let (f, here) = self.server.told_or_asked(dir, &found, &dots, above.as_deref()).await?;
        if let Some(here) = here.filter(|_| f == Folder::Real) {
            self.real.insert(dir.to_string(), here);
        }
        self.listed.insert(dir.to_string(), (items, dots));
        match f {
            Folder::Real => Ok(false),
            Folder::Link => Ok(true),
            Folder::Unknown => Err(found.untold(dir)),
        }
    }
}

/// What LIST tells of a file (`Server::files_told`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FileTold {
    /// A link.
    pub link: bool,
    /// A file for sure, on a server that lists every link as one (`lists_links`).
    pub file: bool,
    /// Its date, as LIST gives it: the same form for every file (MLSD, to the second and in UTC,
    /// may be refused for one folder and not for another).
    pub modified: Option<SystemTime>,
}

impl Server {
    /// What LIST tells of each file and link of `dir`, by name, for Duplicates (FTPFC, 23/12). A
    /// name shown twice is not here: which line is whose cannot be told.
    pub(crate) async fn files_told(&self, dir: &str) -> Result<HashMap<String, FileTold>, Error> {
        let items = self.list_only(dir).await?;
        let mut count: HashMap<&str, usize> = HashMap::new();
        for f in &items {
            *count.entry(&f.name).or_default() += 1;
        }
        let once = items.iter().filter(|f| !f.dir && count[f.name.as_str()] == 1);
        Ok(once
            .map(|f| {
                // No date read is the first second of 1970.
                let modified = Some(f.modified).filter(|m| *m != SystemTime::UNIX_EPOCH);
                (f.name.clone(), FileTold { link: f.link, file: !f.link && f.sure && self.lists_links(), modified })
            })
            .collect())
    }
}
