//! The files being saved (`App::saving`), each by its place and its path: two phones, two servers, or
//! one and this computer often have the same paths, and a save on one says nothing of the other.

use std::collections::HashSet;

use crate::App;
use crate::address::without_password;

/// `a` and `b` are the same place: a server's address may come with its password or without.
pub(crate) fn same_place(a: &str, b: &str) -> bool {
    a == b || without_password(a) == without_password(b)
}

#[derive(Debug, Default)]
pub(crate) struct Saving(HashSet<(String, String)>);

impl Saving {
    /// The file `path` of the place `base` is being prepared or saved, until `end`.
    pub(crate) fn begin(&mut self, base: &str, path: impl Into<String>) {
        self.0.insert((without_password(base), path.into()));
    }

    pub(crate) fn end(&mut self, base: &str, path: &str) {
        self.0.remove(&(without_password(base), path.to_string()));
    }

    pub(crate) fn has(&self, base: &str, path: &str) -> bool {
        // Asked in every frame, with nothing being saved nearly always.
        !self.0.is_empty() && self.0.contains(&(without_password(base), path.to_string()))
    }

    /// The file `path` of any place.
    pub(crate) fn has_anywhere(&self, path: &str) -> bool {
        self.0.iter().any(|(_, p)| p == path)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// Each place, without its password, and path.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(base, path)| (base.as_str(), path.as_str()))
    }

    /// The paths of those of the place `base`.
    pub(crate) fn of(&self, base: &str) -> impl Iterator<Item = &str> {
        let base = without_password(base);
        self.iter().filter(move |(b, _)| *b == base).map(|(_, path)| path)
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
