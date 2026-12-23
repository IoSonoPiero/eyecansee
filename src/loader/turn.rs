//! Saving an image over itself after a turn: made in memory, then written over the original.
//! Moved out of `loader.rs` on 2026-12-22, without changes.

use std::sync::Arc;

use super::{Loader, Msg, replaced};
use crate::replace::{turned, turned_bytes};
use crate::save_back::pages;
use crate::source;

/// What "Save" from the viewer is to write once confirmed (`Loader::prepare`).
#[derive(Clone)]
pub struct Made {
    /// Empty for a video, turned as it is saved.
    pub data: Arc<Vec<u8>>,
    /// Whether it lost quality.
    pub lossy: bool,
    /// Of a TIFF turned by its pages, the SHA-256 of the file it was made from: the one it may
    /// go over (`Loader::replace_with`).
    pub seen: Option<[u8; 32]>,
}

impl Loader {
    /// Can "Save" overwrite `path`? It needs renaming (not on FTP), and not under gvfs, where
    /// renaming can lose the original, nor on a temporary copy made by Windows (`replace::replace`).
    pub fn can_overwrite(&self, path: &str) -> bool {
        self.no_overwrite(path).is_none()
    }

    /// Why "Save" cannot overwrite `path`: the text id, or `None` when it can.
    pub fn no_overwrite(&self, path: &str) -> Option<&'static str> {
        self.op.no_overwrite(path)
    }

    /// "Save" from the viewer, first half: the image turned in memory. The confirmation shows
    /// whether it lost quality, then `replace_with` writes exactly that. Of a TIFF of several pages
    /// only `page` (from 0), the one shown; `seen`: the pages the viewer has of the file, of which it
    /// must still be that one.
    pub fn prepare(&self, path: String, turn: crate::transform::Turn, page: usize, seen: Option<Arc<crate::frames::Sequence>>, anyway: bool) {
        let (op, tx, ctx, anyway) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), crate::view_memory::anyway(&self.base, &path, anyway));
        self.rt.spawn(async move {
            // A video is turned when it is saved (`replace`), by its rotation only: nothing to make before.
            let r = match crate::inside::is_video(&op, &path).await {
                Ok(true) => Ok(Made { data: Arc::default(), lossy: false, seen: None }),
                Ok(false) => made(&op, &path, (turn, page), seen, anyway).await,
                Err(e) => Err(e),
            };
            let _ = tx.send(Msg::Prepared(path, (turn, page), r));
            ctx.request_repaint();
        });
    }

    /// "Save" from the viewer, confirmed: `made` over `path`. Not over a TIFF that is no longer the
    /// file it was made from: the question may have been open for long, and the pages may have
    /// changed meanwhile. As the editor does (`edit_page::save`).
    pub fn replace_with(&self, path: String, made: Made, how: source::Deletion) {
        let (op, tx, ctx, base) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), self.base.clone());
        self.rt.spawn(async move {
            let still = match made.seen {
                Some(seen) => pages::still(&op, &path, seen).await,
                None => Ok(true),
            };
            let r = match still {
                Ok(true) => crate::kept::replace(&op, &base, &path, made.data.to_vec(), how).await,
                Ok(false) => Err((changed(&path), None)),
                Err(e) => Err((e, None)),
            };
            let _ = tx.send(replaced(path, r));
            ctx.request_repaint();
        });
    }

    /// A kept image sent again ("Try again" of its window), to the place it was going.
    pub fn replace_kept(&self, k: crate::kept::Kept) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let store = crate::kept::retry_store(&k);
            // The phone opened here: the open folder of that phone may still hold the session that
            // broke (#40).
            let renewed = store.as_ref().ok().filter(|_| k.store.is_none()).cloned();
            let r = match (store, tokio::fs::read(&k.file).await) {
                (Ok(store), Ok(data)) => crate::kept::send(&store, &k.base, &k.path, data, k.how, k.send).await,
                (Err(e), _) => Err((e, Some(Box::new(k.clone())))),
                (_, Err(e)) => Err((("error-detail", e.to_string()), Some(Box::new(k.clone())))),
            };
            for msg in crate::kept::retried(&k.base, k.path, renewed, r) {
                let _ = tx.send(msg);
            }
            ctx.request_repaint();
        });
    }

    /// "Save" on images of the grid: each turned in its own format and written over itself, one
    /// after the other; those that cannot be (`SKIPPED`) are left as they are. A TIFF of several
    /// pages with all of them turned.
    pub fn replace(&self, paths: Vec<String>, turn: crate::transform::Turn, how: source::Deletion) {
        let (op, tx, ctx, base) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), self.base.clone());
        self.rt.spawn(async move {
            for path in paths {
                // A video: only its rotation changes, the streams copied, never read here whole (#125).
                let r = match crate::inside::is_video(&op, &path).await {
                    Ok(true) => crate::video_turn::replace(&op, &path, turn.parts().1, how).await.map_err(|e| (e, None)),
                    Ok(false) => match turned(&op, &path, (turn, None), crate::view_memory::anyway(&base, &path, false)).await {
                        Ok((data, _)) => crate::kept::replace(&op, &base, &path, data, how).await,
                        Err(e) => Err((e, None)),
                    },
                    Err(e) => Err((e, None)),
                };
                let _ = tx.send(replaced(path, r));
                ctx.request_repaint();
            }
        });
    }
}

fn changed(path: &str) -> source::Error {
    ("save-file-changed", source::name(path).to_string())
}

/// The file `path` turned for `Loader::prepare`.
async fn made(op: &source::Store, path: &str, (turn, page): (crate::transform::Turn, usize), pages_seen: Option<Arc<crate::frames::Sequence>>, anyway: bool) -> Result<Made, source::Error> {
    let bytes = crate::replace::read_to_turn(op, path, turn, anyway).await?;
    let name = source::name(path).to_string();
    let look = move || {
        let seen = pages::in_pages(&bytes, &name).then(|| crate::tiff_file::mark::sha256(&bytes));
        (bytes, seen)
    };
    let (bytes, seen) = tokio::task::spawn_blocking(look).await.map_err(|e| ("error-detail", e.to_string()))?;
    let (data, lossy) = page_seen(turned_bytes(bytes, path, turn, Some(page)).await?, pages_seen, (turn, page), path).await?;
    Ok(Made { data: Arc::new(data), lossy, seen })
}

/// The file with a page of a TIFF turned (`made`), when that page, `page`, is the one of the pages
/// `seen`: another program may have written the file since, with its pages in other places (#439).
/// When its picture does not tell, only the same file does: `seen`, turned by `turn`, gives `made`.
async fn page_seen(made: (Vec<u8>, bool), seen: Option<Arc<crate::frames::Sequence>>, (turn, page): (crate::transform::Turn, usize), path: &str) -> Result<(Vec<u8>, bool), source::Error> {
    let same = move || {
        let same = match seen.as_deref() {
            Some(crate::frames::Sequence::Pages(pages)) => pages.with_file(|file| {
                let again = || crate::save_back::pages::turned(file, turn, Some(page)).is_ok_and(|again| again == made.0);
                crate::tiff_file::mark::same_page(file, &made.0, page).unwrap_or_else(again)
            }),
            _ => true,
        };
        same.then_some(made)
    };
    let made = tokio::task::spawn_blocking(same).await.map_err(|e| ("error-detail", e.to_string()))?;
    made.ok_or_else(|| changed(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transform::{Op, Turn};

    /// Save of a turn on a file nobody touched, its last page one that the picture alone hardly tells:
    /// it is that page. On one with the pages in other places it is not.
    #[test]
    fn a_page_hard_to_know_is_saved() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let turn = Turn::default().then(Op::Cw);
        for (n, bytes) in crate::tiff_file::mark::tests::hard_to_know().into_iter().enumerate() {
            let count = crate::tiff_file::count(&bytes, "a.tif").unwrap();
            let seen = crate::frames::Pages::new("", "a.tif", bytes.clone()).unwrap_or_else(|_| panic!("file {n}: not pages"));
            let seen = Arc::new(crate::frames::Sequence::Pages(Box::new(seen)));
            let save = |now: &[u8], page: usize| {
                let made = crate::save_back::pages::turned(now, turn, Some(page)).unwrap();
                rt.block_on(page_seen((made.clone(), false), Some(seen.clone()), (turn, page), "a.tif")).map(|r| assert!(r.0 == made)).map_err(|e| e.0)
            };
            assert_eq!(save(&bytes, count - 1), Ok(()), "file {n}: said to have changed");
            let back = crate::tiff_file::rewrite::keep(&bytes, &(0..count).rev().collect::<Vec<_>>()).unwrap();
            assert_eq!(save(&back, count - 1), Err("save-file-changed"), "file {n}: the first page in the place of the last");
            if n == 1 {
                let moved = crate::tiff_file::rewrite::keep(&bytes, &[0, 2, 1]).unwrap();
                assert_eq!(save(&moved, 1), Err("save-file-changed"), "file {n}: the page after in its place");
            }
        }
    }
}
