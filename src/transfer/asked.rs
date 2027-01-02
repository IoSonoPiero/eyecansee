//! INCSOS: the files a paste replaces, as they were once the user had answered Replace. One changed
//! since then is not the one meant to go: where a file replaced is deleted for good (a phone, a
//! server, a disk without a trash), it stays (`replace::seen::Asked`), and the end of the paste names
//! it. Looked at as the paste starts: asked with the question, a phone or a slow server would hold
//! its window.
//!
//! INCSOSDOM: one changed while the question was open is told by the two listings of the folder, that the
//! question came from (`transfer::question`) and that the paste starts with, so nothing more is asked of the
//! place. Not the files of a folder that merges: the question does not look into it.

use std::sync::atomic::Ordering;

use futures_util::StreamExt;

use super::item::Present;
use super::names::Names;
use super::{List, Planned, Progress, Store, name};
use crate::replace::seen::{Asked, There, alike};

/// The requests under way at once; a phone answers them one by one, an FTP server four.
const AT_ONCE: usize = 8;

/// The files `plan` replaces, its folders apart (`merged`), and the sidecars there; `present`: the folder they are
/// in, as listed now.
pub(super) async fn plan(to: &Store, plan: &[Planned], present: &Names, p: &Progress) {
    let sides = plan.iter().flat_map(|(_, _, _, sides)| sides.iter().map(|(_, dest, exists)| (dest, *exists)));
    let files = plan.iter().map(|(_, dest, exists, _)| (dest, *exists)).chain(sides);
    let files = files.filter(|(dest, exists)| *exists && !dest.ends_with('/')).map(|(dest, _)| dest.clone());
    let (changed, files): (Vec<_>, Vec<_>) = files.partition(|dest| since_question(dest, present, p));
    p.asked.lock().unwrap().extend(changed.into_iter().map(|dest| (dest, There::Changed)));
    look(to, files, p).await;
}

/// Whether the file at `dest` is another one in `present` than when the question opened.
fn since_question(dest: &str, present: &Names, p: &Progress) -> bool {
    let Some(there) = present.get(name(dest)) else { return false };
    let (Some(before), Some(now)) = (p.question.get(there), present.listed(there)) else { return false };
    let changed = !alike(before, now);
    if changed {
        log!("paste over {dest:?}: changed while the question was open: {before:?}, {now:?} now");
    }
    changed
}

/// The files replaced in the folders that merge into one already there; what is in each, read for
/// this, is in `there` for the copy.
pub(super) async fn merged(to: &Store, there: &mut Present, copies: &[Planned], lists: &[List], p: &Progress) {
    let mut files = Vec::new();
    for (_, list) in copies.iter().zip(lists).filter(|((src, _, exists, _), _)| *exists && src.ends_with('/')) {
        for (_, dest, _) in list {
            if p.cancel.load(Ordering::Relaxed) {
                return;
            }
            if dest.ends_with('/') {
                there.made(to, dest).await;
            } else if there.has(to, dest).await == Some(true) {
                files.push(dest.clone());
            }
        }
    }
    look(to, files, p).await;
}

/// `files` of `to` as they are now. One that cannot be asked about is replaced as it is.
async fn look(to: &Store, files: Vec<String>, p: &Progress) {
    let ask = |dest: String| async move {
        if p.cancel.load(Ordering::Relaxed) {
            return None;
        }
        let now = to.stamp(&dest).await.inspect_err(|e| log!("paste over {dest:?}: its size and date not known: {e:?}")).ok()?;
        Some((dest, There::As(now)))
    };
    let seen: Vec<_> = futures_util::stream::iter(files).map(ask).buffer_unordered(AT_ONCE).collect().await;
    p.asked.lock().unwrap().extend(seen.into_iter().flatten());
}

/// The file at `dest` as it was then.
pub(super) fn of(dest: &str, p: &Progress) -> Asked {
    Asked(p.asked.lock().unwrap().get(dest).cloned())
}

/// A file of this paste is at `dest` now: another one of it with the same name takes its place.
pub(super) fn replaced(dest: &str, p: &Progress) {
    p.asked.lock().unwrap().remove(dest);
}

/// What a test does as the turn of a file comes, told where the file goes: the paste has looked at
/// what is there, and has not replaced it yet.
#[cfg(test)]
type Turn = Box<dyn FnMut(&str)>;

#[cfg(test)]
thread_local! {
    pub(super) static TURN: std::cell::RefCell<Option<Turn>> = const { std::cell::RefCell::new(None) };
}

/// The turn of the file that goes to `dest` (`TURN`).
#[cfg(test)]
pub(super) fn turn(dest: &str) {
    TURN.with(|turn| turn.borrow_mut().iter_mut().for_each(|f| f(dest)));
}

#[cfg(test)]
mod tests;
