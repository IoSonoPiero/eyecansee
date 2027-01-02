//! A save of the editor planned in the background: the file it starts from, the one it goes over and
//! what it loses (`prepare`), then the file made once confirmed (`make`). Moved out of `save.rs` on
//! 2026-12-30.

use std::sync::Arc;

use super::Written;
use crate::edit::save::Plan;
use crate::edit_page::pages::{self, Page};
use crate::encode::Original;
use crate::kept::Send;
use crate::meta_strip::Keep;
use crate::replace::seen::Seen;
use crate::source;
use crate::tiff_file::mark::sha256;

/// A save planned in the background: what it writes and loses (`Plan`), where it goes and how,
/// the original's bytes (kept for the next saves: they start from it, never from what was
/// written since), and what makes the file once confirmed (`make`).
pub struct Prepared {
    pub(super) plan: Plan,
    pub(super) doc: crate::edit::doc::Doc,
    pub(super) original: Arc<Original>,
    word: String,
    taken: Vec<String>,
    pub(in crate::edit_page) target: String,
    pub(in crate::edit_page) send: Send,
    pub(super) over: bool,
    /// The copy saved before is gone or was changed by another program: a new one is made.
    pub(super) gone: bool,
    pub(super) bytes: Arc<Vec<u8>>,
    /// What the file keeps of the original's metadata, chosen in the confirmation (#55).
    pub(super) keep: Keep,
    /// The image has a cover box and the photo records where it was taken, in the file's format:
    /// with **All** the confirmation says so (#359).
    pub(super) place: bool,
    /// The page of a TIFF of several that is edited: `bytes` and the file made have them all.
    pub(super) part: Option<Page>,
    /// Where that page is in `bytes`; 0 for any other file.
    pub(super) at: usize,
    /// The TIFF of several pages it goes over, as it was when this was planned: written over only
    /// while it is still that.
    pub(super) seen: Option<[u8; 32]>,
    /// The file it goes over, asked again right before it is put away (`replace::seen`); `None`: a new
    /// one.
    pub(in crate::edit_page) there: Option<Seen>,
    /// What the page edited is no more, as a Fluent id (`pages::becomes`).
    pub(in crate::edit_page) becomes: Option<&'static str>,
}

impl Prepared {
    /// The same save planned again with the metadata kept as `keep` says, the target the same.
    pub(in crate::edit_page) fn keeping(&self, keep: Keep, name: &str) -> Result<Prepared, source::Error> {
        let mut plan = planned((&self.doc, &self.original), (&self.bytes, self.part), (name, &self.word, &self.taken), keep)?;
        plan.name = self.plan.name.clone();
        let becomes = pages::becomes(&self.bytes, self.part, &plan);
        let (doc, original, word, taken, target, bytes) = (self.doc.clone(), self.original.clone(), self.word.clone(), self.taken.clone(), self.target.clone(), self.bytes.clone());
        Ok(Prepared { plan, doc, original, word, taken, target, send: self.send, over: self.over, gone: self.gone, bytes, keep, place: self.place, part: self.part, at: self.at, seen: self.seen, there: self.there.clone(), becomes })
    }

    /// The choice of the metadata is offered: the original has some, and the file's format holds it.
    pub(super) fn offers_keep(&self) -> bool {
        self.original.has_meta() && self.plan.format.holds_meta()
    }
}

/// What the save writes of the file `bytes`: of the page `part` of a TIFF of several, or of its
/// picture.
fn planned((doc, original): (&crate::edit::doc::Doc, &Original), (bytes, part): (&[u8], Option<Page>), (name, word, taken): (&str, &str, &[String]), keep: Keep) -> Result<Plan, source::Error> {
    match part {
        Some(page) => page.plan((doc, original), bytes, (name, word, taken), keep),
        None => crate::edit::save::plan_keeping(doc, original, bytes, name, word, taken, keep),
    }
}

/// The save of `doc` on `original` (its file `path`, its bytes if already read): a copy (`over`
/// false) or over the original. A copy goes over the one written before (`written`) while it is
/// still that file, otherwise is a new one with the first free name; over the original, the first
/// time the original goes to a trash, the next times what was written before is replaced (while
/// it is still that), only the true original in the trash. `at`: the page of a TIFF of several that
/// `original` is, where it was in `bytes`, or in the file when it was opened (`pages::start`).
/// `opened`: what any other file was when the page read it; changed since, by anyone, it is not
/// overwritten (Piero, 24/12), nor is one changed since the last Overwrite.
pub(crate) async fn prepare(store: &crate::source::Store, (path, at): (&str, usize), (doc, original): (&crate::edit::doc::Doc, Arc<Original>), (bytes, opened): (Option<Arc<Vec<u8>>>, Option<Seen>), (word, over, written, keep): (String, bool, Option<Written>, Keep)) -> Result<Prepared, source::Error> {
    let several = original.mark.is_some_and(|m| m.several);
    let (still, there) = goes_over(store, path, (over, several), written.as_ref(), opened).await?;
    // The file as it is: at the first save, and to go over a TIFF others changed since the last.
    let now = match &bytes {
        Some(_) if !over || still || !several => None,
        _ => Some(Arc::new(crate::open_copy::read(store, path).await?)),
    };
    let taken: Vec<String> = store.names(&source::parent(path)).await?.into_iter().collect();
    let (d, o, name, (w2, t2)) = (doc.clone(), original.clone(), source::name(path).to_string(), (word.clone(), taken.clone()));
    // What the last save left there.
    let last = written.as_ref().filter(|_| over).map(|w| (w.sha, w.page));
    let made = tokio::task::spawn_blocking(move || {
        let seen = over.then(|| now.as_ref().map(|now| sha256(now)).or(last.map(|l| l.0))).flatten();
        let (b, at) = pages::start(o.mark, (bytes, at), now, last.map(|l| l.1), &name)?;
        let part = Page::of(&b, &name, at);
        // Of one read here, its bytes too.
        let there = there.map(|t| Seen { sha: t.sha.or(seen), ..t });
        let seen = seen.filter(|_| part.is_some() || several);
        let plan = planned((&d, &o), (&b, part), (&name, &w2, &t2), keep)?;
        let becomes = pages::becomes(&b, part, &plan);
        Ok::<_, source::Error>((plan, part, becomes, (b, at, seen, there)))
    });
    let (mut plan, part, becomes, (bytes, at, seen, there)) = made.await.map_err(|e| ("error-detail", e.to_string()))??;
    let (target, send, gone) = match (over, written) {
        (true, _) => (path.to_string(), if still { Send::Again } else { Send::Keeping }, false),
        (false, Some(w)) if still => (w.path, Send::Again, false),
        (false, w) => (format!("{}{}", source::parent(path), plan.name), Send::Create, w.is_some()),
    };
    if !over {
        plan.name = source::name(&target).to_string();
    }
    // The gain map of an Ultra HDR photo has metadata of its own.
    let place = doc.has_cover() && (original.has_place(plan.format) || crate::ultrahdr::gain_has_place(&bytes, true));
    Ok(Prepared { plan, doc: doc.clone(), original, word, taken, target, send, over, gone, bytes, keep, place, part, at, seen, there, becomes })
}

/// The file a save goes over: whether it is still the one this page wrote last (`written`), and what
/// it is now. Over the original (`over`), a file alone must be that one or, before any, the one
/// `opened`: an error otherwise, or when it is gone. A TIFF of `several` pages is looked at by its
/// pages (`pages::start`).
pub(in crate::edit_page) async fn goes_over(store: &crate::source::Store, path: &str, (over, several): (bool, bool), written: Option<&Written>, opened: Option<Seen>) -> Result<(bool, Option<Seen>), source::Error> {
    if let Some(w) = written {
        let there = Seen::of(store, &w.path).await;
        if store.read(&w.path).await.is_ok_and(|b| sha256(&b) == w.sha) {
            return Ok((true, Some(there.with(w.sha))));
        }
    }
    let wanted = written.map(|w| Seen { stamp: None, sha: Some(w.sha) }).or(opened).filter(|_| !several);
    Ok((false, match wanted {
        _ if !over => None,
        Some(wanted) => Some(wanted.unchanged(store, path).await?),
        None => Some(Seen::of(store, path).await),
    }))
}

/// The file of a confirmed save: made now (the slow part), or already made by `plan`.
pub(crate) fn make(p: &Prepared, name: &str) -> Result<Vec<u8>, source::Error> {
    if let Some(data) = &p.plan.data {
        return Ok(data.clone());
    }
    if let Some(page) = p.part {
        return page.make((&p.doc, &p.original), &p.bytes, p.keep);
    }
    crate::edit::save::save_keeping(&p.doc, &p.original, &p.bytes, name, &crate::decode::usvg_options(), p.keep)
}

/// The TIFF `path` is still the file the save was planned on (`Prepared::seen`): the question may
/// have been open for long, and the pages may have changed place meanwhile.
pub(super) async fn still_seen(store: &crate::source::Store, path: &str, seen: [u8; 32]) -> Result<(), source::Error> {
    if crate::save_back::pages::still(store, path, seen).await? { Ok(()) } else { Err(pages::changed(source::name(path))) }
}
