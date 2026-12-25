//! Items in EyeCanSee's trash folders below a folder pasted: left out of a copy, named for the
//! message at its end; taken along by a move, without replacing anything in a trash already there.

use std::collections::{HashMap, HashSet};

use futures_util::future::BoxFuture;

use super::Progress;
use crate::source::{Store, TRASH_DIR, name};

/// Where the first trash folder in `rel` ends, its "/" included: a whole name, at any depth.
pub(super) fn trash_end(rel: &str) -> Option<usize> {
    let marker = format!("{TRASH_DIR}/");
    rel.match_indices(&marker).find(|(i, _)| *i == 0 || rel.as_bytes()[i - 1] == b'/').map(|(i, _)| i + marker.len())
}

/// The trash folder holding `path`, left out of a copy by `place` (`below`: where the path below
/// the folder copied starts), named once for the message at the end (CTN): it was left out in
/// silence, also a folder of the user with that very name.
pub(super) fn trash_left(path: &str, below: usize, p: &Progress) {
    let Some(end) = trash_end(&path[below..]) else { return };
    let folder = &path[..below + end];
    let mut left = p.trash_left.lock().unwrap();
    if !left.iter().any(|f| f == folder) {
        left.push(folder.to_string());
    }
}

/// Names taken in a trash folder of the destination, and what each item of the source's trash became.
pub(super) type Trashes = HashMap<String, (HashSet<String>, HashMap<String, String>)>;

/// Where an item found below a pasted folder goes, relative to the folder's destination `dest`.
/// Items in EyeCanSee's trash folders are left out of a copy (`None`, named by `trash_left`) but
/// come along in a move: the original folder is deleted afterwards, and its trash with it (lost
/// before 0.73.1). In a
/// trash that is already at the destination (merging folders) nothing is replaced: an item whose
/// name is taken becomes "name (2)", as when keeping both, and what it contains follows it; a
/// photo with its sidecars (`sidecar_follow::new_pair_names`, TD13). `from`: the source and the
/// folder pasted.
pub(super) async fn place(to: &Store, (from, src): (&Store, &str), dest: &str, rel: &str, cut: bool, trashes: &mut Trashes) -> Option<String> {
    let Some(end) = trash_end(rel) else {
        return Some(rel.to_string());
    };
    if !cut {
        return None;
    }
    let (trash, rest) = rel.split_at(end);
    if rest.is_empty() {
        return Some(rel.to_string());
    }
    if !trashes.contains_key(trash) {
        let mut taken = to.names(&format!("{dest}{trash}")).await.unwrap_or_default();
        let mut pairs = HashMap::new();
        if !taken.is_empty() {
            pairs = pairs_in((from, to.count()), format!("{src}{trash}"), &mut taken).await;
        }
        trashes.insert(trash.to_string(), (taken, pairs));
    }
    let (taken, renamed) = trashes.get_mut(trash)?;
    let (top, below) = rest.split_once('/').map_or((rest, None), |(t, b)| (t, Some(b)));
    let new = renamed
        .entry(top.to_string())
        .or_insert_with(|| {
            let n = to.free_name(taken, top);
            taken.insert(n.clone());
            n
        })
        .clone();
    Some(match below {
        Some(b) => format!("{trash}{new}/{b}"),
        None => format!("{trash}{new}"),
    })
}

/// The new names of the photos of the source's trash folder `there` and of their sidecars, where
/// `taken` are the names (`sidecar_follow::new_pair_names`). Boxed here: inline, its future made
/// the one of every paste too big for the stack of a test thread in a debug build.
fn pairs_in<'a>((from, count): (&'a Store, crate::trash::Count), there: String, taken: &'a mut HashSet<String>) -> BoxFuture<'a, HashMap<String, String>> {
    Box::pin(async move {
        let files = from.children(&there).await.unwrap_or_default().into_iter().filter(|p| !p.ends_with('/')).map(|p| name(&p).to_string()).collect();
        crate::sidecar_follow::new_pair_names(from, (&there, count), &files, taken).await
    })
}
