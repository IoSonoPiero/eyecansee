//! The files being saved (`App::saving`), each by its place and its path: two phones, two servers, or
//! one and this computer often have the same paths, and a save on one says nothing of the other.

use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;
use std::sync::Mutex;

use crate::App;
use crate::address::without_password;

/// `a` and `b` are the same place: a server's address may come with its password or without.
pub(crate) fn same_place(a: &str, b: &str) -> bool {
    a == b || without_password(a) == without_password(b)
}

/// The address each server was last reached at, by its name as the user wrote it.
static REACHED: Mutex<BTreeMap<String, IpAddr>> = Mutex::new(BTreeMap::new());

/// A connection to the server `host` was made, at `peer`.
pub(crate) fn reached(host: &str, peer: IpAddr) {
    REACHED.lock().unwrap().insert(host.to_ascii_lowercase(), peer.to_canonical());
}

/// The address of the server `host` (in small letters): itself, or where it was `reached`. The network
/// is never asked: the window asks this while something is saved.
fn number(host: &str) -> Option<IpAddr> {
    let written = host.trim_matches(['[', ']']).parse::<IpAddr>().ok().map(|n| n.to_canonical());
    written.or_else(|| REACHED.lock().unwrap().get(host).copied())
}

/// `a` and `b` may lead to the same files: the same place, or one server or network share by two
/// addresses (a server's name and its number, or two names of it, once connected to by each name; two
/// drive letters of one share, DUEVIC).
/// Only to hold a second save of a file back (both would write the same hidden file): the end of a
/// save goes by `same_place`. Two accounts of one server are held back too.
fn may_be_same_place(a: &str, b: &str) -> bool {
    // ponytail: two numbers of one server (IPv4 and IPv6, a VPN), and a drive letter of a folder in the
    // share of another, are not seen; a letter counts as any share, and two servers behind one number as
    // one. The identity of the server or of the volume would tell.
    let server = |base: &str| {
        let url = url::Url::parse(base).ok().filter(|u| matches!(u.scheme(), "ftp" | "ftps" | "sftp"))?;
        url.host_str().map(str::to_ascii_lowercase)
    };
    let share = |base: &str| base.starts_with(r"\\");
    let letter = |base: &str| matches!(base.as_bytes(), [l, b':', ..] if l.is_ascii_alphabetic());
    same_place(a, b)
        || server(a).zip(server(b)).is_some_and(|(a, b)| a == b || number(&a).is_some_and(|n| number(&b) == Some(n)))
        || (share(a) && letter(b))
        || (letter(a) && share(b))
        || (share(a) && a.eq_ignore_ascii_case(b))
        || (letter(a) && letter(b) && a[2..].eq_ignore_ascii_case(&b[2..]) && crate::network::one_share(char::from(a.as_bytes()[0]), char::from(b.as_bytes()[0])))
}

/// Each with whether it is a new file, under a name nothing has: the editor's first copy.
#[derive(Debug, Default)]
pub(crate) struct Saving(HashMap<(String, String), bool>);

impl Saving {
    /// The file `path` of the place `base` is being prepared or saved, until `end`.
    pub(crate) fn begin(&mut self, base: &str, path: impl Into<String>) {
        self.begin_as(base, path, false);
    }

    /// `begin`, for a file that may be a `new` one.
    pub(crate) fn begin_as(&mut self, base: &str, path: impl Into<String>, new: bool) {
        self.0.insert((without_password(base), path.into()), new);
    }

    pub(crate) fn end(&mut self, base: &str, path: &str) {
        self.0.remove(&(without_password(base), path.to_string()));
    }

    pub(crate) fn has(&self, base: &str, path: &str) -> bool {
        // Asked in every frame, with nothing being saved nearly always.
        !self.0.is_empty() && self.0.contains_key(&(without_password(base), path.to_string()))
    }

    /// `path` of the place `base` is held back: it, or what may be the same file by another address,
    /// is being saved.
    pub(crate) fn holds(&self, base: &str, path: &str) -> bool {
        self.iter().any(|(b, p)| p == path && may_be_same_place(b, base))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// The file `path` of the place `base`, as `iter` gives them, is a new one.
    pub(crate) fn is_new(&self, base: &str, path: &str) -> bool {
        self.0.get(&(base.to_string(), path.to_string())) == Some(&true)
    }

    /// Each place, without its password, and path.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.keys().map(|(base, path)| (base.as_str(), path.as_str()))
    }

    /// The paths held back in the place `base` (`holds`).
    pub(crate) fn held_in(&self, base: &str) -> impl Iterator<Item = &str> {
        self.iter().filter(move |(b, _)| may_be_same_place(b, base)).map(|(_, path)| path)
    }

    #[cfg(test)]
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

impl App {
    /// `base` is the place open now.
    pub(crate) fn place_open(&self, base: &str) -> bool {
        same_place(base, &self.base)
    }
}
