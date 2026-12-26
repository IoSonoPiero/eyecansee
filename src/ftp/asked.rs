//! A folder that the listings do not tell from a link to a folder (`tree::Folder::Unknown`), asked
//! of the server itself with MLST (SYNFTP, 26/12). The FTP server of a Synology NAS writes a link as
//! one in MLSD ("type=Os.unix=slink:<where>") and in LIST, but gives no lines "." and ".." in either,
//! so that no folder there could be deleted, nor its trash emptied, nor a folder moved away. Its MLST
//! of "<folder>/." and "<folder>/.." gives what those lines would (`listing::Dots`), and
//! `tree::link_by_dots` tells the folder by them, as by the lines.
//!
//! Those answers can only make a folder a real one, never a link: whatever does not fit leaves it
//! not told, and nothing goes. What a link could pass by is closed one by one (`Server::asked`): a
//! server not known to answer as that one does (`FACTS`), a ".." taken off the path as text, which
//! says of a link what it says of a folder (`Server::up_by_text`), a link to a folder beside it,
//! whose ".." is the same folder (`alone`).

use std::collections::HashMap;
use std::sync::atomic::Ordering;

use suppaftp::{FtpError, Status};

use super::listing::{self, Dots, Item};
use super::tree::link_by_dots;
use super::{Conn, Server, abs, after, error, waited};
use crate::source::{Error, parent};

/// The facts of a line of MLST of the FTP server of a Synology NAS, in its order (seen 26/12): not
/// those of ProFTPD (`perm`, `UNIX.groupname`) nor of Pure-FTPd. An answer with others is of a server
/// not known: one that shows links as folders and resolves ".." in its own way, step by step but as
/// text, could not be told from its answers.
const FACTS: [&str; 7] = ["modify", "type", "unique", "size", "UNIX.mode", "UNIX.owner", "UNIX.group"];

/// The name of an item that is not there (`Server::up_by_text`).
const NOTHING: &str = ".eyecansee-not-there";

/// The `unique` of the folder a line of MLST tells, with the facts `FACTS`; `None` of anything else.
fn folder(line: &str) -> Option<String> {
    let (facts, _) = line.trim_start().split_once("; ")?;
    let keys = facts.split(';').map(|f| f.split_once('=').map_or(f, |(key, _)| key));
    let known = keys.map(str::to_ascii_lowercase).eq(FACTS.map(str::to_ascii_lowercase));
    let kind = listing::fact(line, "type")?;
    let dir = ["dir", "cdir", "pdir"].iter().any(|k| kind.eq_ignore_ascii_case(k));
    listing::unique(line).filter(|_| known && dir)
}

/// The folders of a listing whose `unique` no other item of it has, by name, with that `unique`.
pub(super) fn alone(items: &[Item]) -> HashMap<&str, &str> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for u in items.iter().filter_map(|f| f.unique.as_deref()) {
        *count.entry(u).or_default() += 1;
    }
    let folders = items.iter().filter(|f| f.dir && !f.link && f.sure);
    folders.filter_map(|f| Some((f.name.as_str(), f.unique.as_deref().filter(|u| count[u] == 1)?))).collect()
}

impl Server {
    /// The `unique` of the folder `dir` ("/" at the end), if the server says that it is a real one:
    /// `own` is the `unique` its listing gives it (`alone`), `above` that of the folder holding it,
    /// asked too where no answer gave it yet. `None`: not told. All of these are needed:
    /// - "." and ".." answered, both folders, each with its `unique`, by a server known (`folder`);
    /// - "." the item listed, not a folder it leads to;
    /// - ".." the folder holding it, and "." not that one (`link_by_dots`);
    /// - ".." followed on the disk, not taken off the path (`up_by_text`).
    ///
    /// Every path is whole: the connection stays in the folder it was in.
    pub(super) async fn asked(&self, dir: &str, own: Option<&str>, above: Option<&str>) -> Result<Option<String>, Error> {
        let Some(own) = own else { return Ok(None) };
        let Some(here) = self.folder_at(&format!("{dir}.")).await?.filter(|here| here == own) else { return Ok(None) };
        let Some(up) = self.folder_at(&format!("{dir}..")).await? else { return Ok(None) };
        let holding = match above {
            Some(above) => Some(above.to_string()),
            None => self.folder_at(&format!("{}.", parent(dir))).await?,
        };
        let dots = Dots { here: Some(here), above: Some(up) };
        if link_by_dots(&dots, holding.as_deref()) != Some(false) || self.up_by_text(dir).await? != Some(false) {
            return Ok(None);
        }
        Ok(dots.here)
    }

    /// Whether this server takes ".." off a path as text, with the name before it, asked once with a
    /// name that is not in `dir`, a folder there: only as text is there a folder above it. As text a
    /// link would have the ".." of a folder. `None`: not told (any answer but the folder or "550").
    async fn up_by_text(&self, dir: &str) -> Result<Option<bool>, Error> {
        if let Some(known) = self.up_by_text.get() {
            return Ok(Some(*known));
        }
        let by_text = match self.mlst_told(&format!("{dir}{NOTHING}/..")).await? {
            Ok(_) => true,
            Err(Status::FileUnavailable) => false,
            Err(_) => return Ok(None),
        };
        log!("ftp: \"..\" is {} here", if by_text { "taken off the path as text: folders not told by it" } else { "followed on the disk" });
        Ok(Some(*self.up_by_text.get_or_init(|| by_text)))
    }

    /// The `unique` of the folder at `path`, as MLST tells it (`folder`).
    async fn folder_at(&self, path: &str) -> Result<Option<String>, Error> {
        if self.no_mlst.load(Ordering::Relaxed) {
            return Ok(None);
        }
        Ok(self.mlst_told(path).await?.ok().and_then(|line| folder(&line)))
    }

    /// The line of facts MLST gives for `path`, or the status of the refusal. An answer that is
    /// neither (no line of facts) counts as a refusal, and that connection is not used again.
    async fn mlst_told(&self, path: &str) -> Result<Result<String, Status>, Error> {
        with!(self, path, |c| match c.s.mlst(Some(&abs(path))).await {
            Ok(line) => Ok(Ok(line)),
            Err(FtpError::UnexpectedResponse(r)) if r.status != Status::NotAvailable => {
                if matches!(r.status, Status::NotImplemented | Status::BadCommand) {
                    self.no_mlst.store(true, Ordering::Relaxed);
                }
                Ok(Err(r.status))
            }
            Err(FtpError::BadResponse) => {
                c.ok = false;
                Ok(Err(Status::Unknown))
            }
            Err(e) => Err(e),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines as the NAS writes them, every value made up: a folder has its `unique`; a link, a file,
    /// a `unique` missing or empty, other facts or another order have none.
    #[test]
    fn synftp_only_a_folder_of_a_server_known() {
        let line = |kind: &str, unique: &str| format!("modify=20260101000000;type={kind};{unique}size=18;UNIX.mode=0777;UNIX.owner=fake;UNIX.group=users; /share/top/real");
        assert_eq!(folder(&line("dir", "unique=F3U143;")).as_deref(), Some("F3U143"));
        assert_eq!(folder(&line("pdir", "unique=F3U142;")).as_deref(), Some("F3U142"));
        for (kind, unique) in [("Os.unix=slink:/share/top/elsewhere/target", "unique=F3U148;"), ("file", "unique=F3U1;"), ("dir", ""), ("dir", "unique=;")] {
            assert_eq!(folder(&line(kind, unique)), None, "{kind} {unique}");
        }
        assert_eq!(folder("modify=20260101000000;perm=flcdmpe;type=dir;unique=F3U143;UNIX.mode=0777; /share/top/real"), None);
        assert_eq!(folder("type=dir;modify=20260101000000;unique=F3U143;size=18;UNIX.mode=0777;UNIX.owner=fake;UNIX.group=users; /share/top/real"), None);
        assert_eq!(folder("no facts"), None);
    }

    /// Lines of MLSD as the NAS writes them, every value made up: its links are read as links, with
    /// that capital "O" too; a folder that another item shares its `unique` with is not alone.
    #[test]
    fn synftp_links_read_and_folders_alone() {
        let line = |kind: &str, unique: &str, name: &str| format!("modify=20260101000000;type={kind};unique={unique};size=18;UNIX.mode=0777;UNIX.owner=fake;UNIX.group=users; {name}\r\n");
        let text = [
            line("dir", "F3U144", "elsewhere"),
            line("Os.unix=slink:/share/top/elsewhere/target", "F3U148", "link"),
            line("Os.unix=slink:elsewhere/target", "F3U149", "relative-link"),
            line("dir", "F3U143", "real"),
            line("dir", "F3U150", "one"),
            line("dir", "F3U150", "two"),
        ];
        let items = listing::items(&text.concat(), true);
        let links: Vec<&str> = items.iter().filter(|f| f.link).map(|f| f.name.as_str()).collect();
        assert_eq!((items.len(), links), (6, vec!["link", "relative-link"]));
        assert_eq!(alone(&items), HashMap::from([("elsewhere", "F3U144"), ("real", "F3U143")]));
    }
}
