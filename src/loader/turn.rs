//! Saving an image over itself after a turn: made in memory, then written over the original.
//! Moved out of `loader.rs` on 2026-12-22, without changes.

use std::sync::Arc;

use super::{Loader, Msg, replaced};
use crate::replace::seen::Seen;
use crate::replace::turned_bytes;
use crate::save_back::pages;
use crate::{source, tiff_file};

/// What "Save" from the viewer is to write once confirmed (`Loader::prepare`).
#[derive(Clone)]
pub struct Made {
    /// Empty for a video, turned as it is saved.
    pub data: Arc<Vec<u8>>,
    /// Whether it lost quality.
    pub lossy: bool,
    /// The file it was made from: the one it may go over (`Loader::replace_with`).
    pub(crate) seen: Option<Seen>,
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
        let (op, tx, ctx, base, anyway) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), self.base.clone(), crate::view_memory::anyway(&self.base, &path, anyway));
        self.rt.spawn(async move {
            // A video is turned when it is saved (`replace`), by its rotation only: nothing to make before.
            let r = match crate::inside::is_video(&op, &path).await {
                Ok(true) => Ok(Made { data: Arc::default(), lossy: false, seen: None }),
                Ok(false) => made(&op, &path, (turn, page), seen, anyway).await,
                Err(e) => Err(e),
            };
            let _ = tx.send(Msg::Prepared(base, path, (turn, page), r));
            ctx.request_repaint();
        });
    }

    /// The same source, for the end of a save whose picture was left (`save_dialogs::left`): it goes
    /// on also once another place is open. It makes no thumbnails.
    pub fn for_saves(&self) -> Self {
        Self {
            rt: self.rt.clone(),
            op: self.op.clone(),
            base: self.base.clone(),
            tx: self.tx.clone(),
            ctx: self.ctx.clone(),
            generation: self.generation.clone(),
            full: self.full.clone(),
            cad: Arc::default(),
            queue: Arc::default(),
            wake: Arc::default(),
            restoring: Arc::default(),
        }
    }

    /// What `prepare` made, over `path`: a video, for which nothing is made, turned as it is
    /// written (#125).
    pub fn write_prepared(&self, path: String, turn: crate::transform::Turn, made: Made, how: source::Deletion) {
        if made.data.is_empty() {
            self.replace(vec![path], turn, how);
        } else {
            self.replace_with(path, made, how);
        }
    }

    /// "Save" from the viewer, confirmed: `made` over `path`. Not over a file that is no longer the
    /// one it was made from: the question may have been open for long, or the picture left, and
    /// meanwhile the file may have changed, or another one taken its name. As the editor does
    /// (`edit_page::save`).
    pub fn replace_with(&self, path: String, made: Made, how: source::Deletion) {
        let (op, tx, ctx, base) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), self.base.clone());
        self.rt.spawn(crate::save_end::under_way(async move {
            let still = match made.seen.as_ref().and_then(|s| s.sha) {
                Some(sha) => pages::still(&op, &path, sha).await,
                None => Ok(true),
            };
            let r = match still {
                Ok(true) => crate::kept::send(&op, &base, &path, made.data.to_vec(), how, crate::kept::Send::Replace, made.seen.as_ref()).await,
                Ok(false) => Err((changed(&path, tiff_file::is_paged(&made.data, source::name(&path))), None)),
                Err(e) => Err((e, None)),
            };
            let _ = tx.send(replaced(base, path, r));
            ctx.request_repaint();
        }));
    }

    /// A kept image sent again ("Try again" of its window), to the place it was going.
    pub fn replace_kept(&self, k: crate::kept::Kept) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn(crate::save_end::under_way(async move {
            let store = crate::kept::retry_store(&k);
            // The phone opened here: the open folder of that phone may still hold the session that
            // broke (#40).
            let renewed = store.as_ref().ok().filter(|_| k.store.is_none()).cloned();
            let r = match (store, tokio::fs::read(&k.file).await) {
                (Ok(store), Ok(data)) => crate::kept::again(&store, &k, data).await,
                (Err(e), _) => Err((e, Some(Box::new(k.clone())))),
                (_, Err(e)) => Err((("error-detail", e.to_string()), Some(Box::new(k.clone())))),
            };
            for msg in crate::kept::retried(&k.base, k.path, renewed, r) {
                let _ = tx.send(msg);
            }
            ctx.request_repaint();
        }));
    }

    /// "Save" on images of the grid: each turned in its own format and written over itself, one
    /// after the other; those that cannot be (`SKIPPED`) are left as they are. A TIFF of several
    /// pages with all of them turned. With the phone gone or answering nothing (`mtp::stops`) those
    /// left are not tried: they end with that error, as the one it went away at (P267). A disk
    /// unplugged is said of each file, by name (D434).
    pub fn replace(&self, paths: Vec<String>, turn: crate::transform::Turn, how: source::Deletion) {
        let (op, tx, ctx, base) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), self.base.clone());
        self.rt.spawn(crate::save_end::under_way(async move {
            let mut gone: Option<source::Error> = None;
            for path in paths {
                if let Some(e) = &gone {
                    let _ = tx.send(Msg::Replaced(base.clone(), path, Err(e.clone())));
                    continue;
                }
                // A video: only its rotation changes, the streams copied, never read here whole (#125).
                let mut r = match crate::inside::is_video(&op, &path).await {
                    Ok(true) => crate::video_turn::replace(&op, &path, turn.parts().1, how).await.map_err(|e| (e, None)),
                    Ok(false) => match all_turned(&op, &path, turn, crate::view_memory::anyway(&base, &path, false)).await {
                        Ok((data, seen)) => crate::kept::replace(&op, &base, &path, data, how, &seen).await,
                        Err(e) => Err((e, None)),
                    },
                    Err(e) => Err((e, None)),
                };
                if let Err((e, _)) = &mut r {
                    if let Some(why) = crate::mtp::stops(&[&op], e).await {
                        *e = why.clone();
                        gone = Some(why);
                    } else if let Some(why) = crate::stick::stops(&[(&op, &path)], e, Some(source::name(&path))) {
                        *e = why;
                    }
                }
                let _ = tx.send(replaced(base.clone(), path, r));
                ctx.request_repaint();
            }
            ctx.request_repaint();
        }));
    }
}

/// The file `path`, of `several` pages, is no longer the one the save was made from.
fn changed(path: &str, several: bool) -> source::Error {
    (pages::changed(several), source::name(path).to_string())
}

/// The file `path` turned for `Loader::replace`, all its pages, and the file as it was read.
async fn all_turned(op: &source::Store, path: &str, turn: crate::transform::Turn, anyway: bool) -> Result<(Vec<u8>, Seen), source::Error> {
    let seen = Seen::of(op, path).await;
    let (bytes, seen) = seen.read(crate::replace::read_to_turn(op, path, turn, anyway).await?).await?;
    #[cfg(test)]
    crate::replace::seen::meanwhile::run(&format!("read {path}"));
    Ok((turned_bytes(bytes, path, turn, None).await?.0, seen))
}

/// The file `path` turned for `Loader::prepare`.
async fn made(op: &source::Store, path: &str, (turn, page): (crate::transform::Turn, usize), pages_seen: Option<Arc<crate::frames::Sequence>>, anyway: bool) -> Result<Made, source::Error> {
    let seen = Seen::of(op, path).await;
    let bytes = crate::replace::read_to_turn(op, path, turn, anyway).await?;
    let name = source::name(path).to_string();
    let look = move || {
        if !page_seen(&bytes, pages_seen.as_deref(), page) {
            // `pages_seen` are always two or more (`frames::Pages::new`).
            return Err(changed(&name, true));
        }
        let seen = seen.with(crate::tiff_file::mark::sha256(&bytes));
        Ok((bytes, seen))
    };
    let (bytes, seen) = tokio::task::spawn_blocking(look).await.map_err(|e| ("error-detail", e.to_string()))??;
    let (data, lossy) = turned_bytes(bytes, path, turn, Some(page)).await?;
    Ok(Made { data: Arc::new(data), lossy, seen: Some(seen) })
}

/// Whether the page `page` of the TIFF `now`, the file about to be turned, is the one of the pages
/// `seen`, the same way up: another program may have written the file since, with its pages in other
/// places (#439) or that one turned already. When its picture does not tell, only the same file does.
fn page_seen(now: &[u8], seen: Option<&crate::frames::Sequence>, page: usize) -> bool {
    let Some(crate::frames::Sequence::Pages(pages)) = seen else { return true };
    pages.with_file(|file| crate::tiff_file::mark::same_page(file, now, page).unwrap_or_else(|| file == now))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Save of a turn on a file nobody touched, its last page one that the picture alone hardly tells:
    /// it is that page. On one with the pages in other places it is not.
    #[test]
    fn a_page_hard_to_know_is_saved() {
        for (n, bytes) in crate::tiff_file::mark::tests::hard_to_know().into_iter().enumerate() {
            let count = crate::tiff_file::count(&bytes, "a.tif").unwrap();
            let seen = crate::frames::Pages::new("", "a.tif", bytes.clone()).unwrap_or_else(|_| panic!("file {n}: not pages"));
            let seen = crate::frames::Sequence::Pages(Box::new(seen));
            let same = |now: &[u8], page: usize| page_seen(now, Some(&seen), page);
            assert!(same(&bytes, count - 1), "file {n}: said to have changed");
            let back = crate::tiff_file::rewrite::keep(&bytes, &(0..count).rev().collect::<Vec<_>>()).unwrap();
            assert!(!same(&back, count - 1), "file {n}: the first page in the place of the last");
            if n == 1 {
                let moved = crate::tiff_file::rewrite::keep(&bytes, &[0, 2, 1]).unwrap();
                assert!(!same(&moved, 1), "file {n}: the page after in its place");
            }
        }
    }

    /// A file changed since the save was made from it, nothing written over it: its pages are named
    /// only when it has several, whatever its name says.
    #[test]
    fn pages_only_of_a_file_with_several() {
        use crate::tiff_file::tests::{document, one_with_thumbnail};
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(3, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let alone = crate::tiff_file::rewrite::keep(&document(true), &[1]).unwrap();
        let (one, pages) = ("save-changed-meanwhile", "save-file-changed");
        let files = [("a.png", png.into_inner(), one), ("a.tif", alone, one), ("small.tif", one_with_thumbnail(), one), ("scan.tif", document(true), pages), ("scan.jpg", document(false), pages)];
        let dir = std::env::temp_dir().join(format!("ecs-turn-changed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let op = source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let loader = Loader::new(rt.handle().clone(), op, "/".into(), tx, eframe::egui::Context::default());
        for (name, data, id) in files {
            std::fs::write(dir.join(name), b"another file").unwrap();
            let made = Made { data: Arc::new(data), lossy: false, seen: Some(Seen { stamp: None, sha: Some([0; 32]) }) };
            loader.replace_with(name.into(), made, source::Deletion::Permanent);
            let Msg::Replaced(_, path, Err(e)) = rx.recv_timeout(crate::test_wait::limit(60)).unwrap() else { panic!("{name}: another message") };
            assert_eq!((path.as_str(), e), (name, (id, name.to_string())));
            assert_eq!(std::fs::read(dir.join(name)).unwrap(), b"another file", "{name}: written over");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// P267: the phone unplugged as the second of three pictures is read. The third is not asked for,
    /// both end with that error, and are on the phone as they were (made-up pictures).
    #[test]
    fn a_phone_gone_stops_the_save() {
        use crate::mtp::unplugged::Plugged;
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(3, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();
        let files = ["DCIM/a.png", "DCIM/b.png", "DCIM/c.png"];
        let phone = Plugged::new("turn", &files.map(|f| (f, png.clone())));
        phone.goes_when(|_, path| path.ends_with("b.png"));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let loader = Loader::new(rt.handle().clone(), phone.store.clone(), phone.base(), tx, eframe::egui::Context::default());
        let turn = crate::transform::Turn::default().then(crate::transform::Op::Cw);
        loader.replace(files.map(|f| phone.path(f)).to_vec(), turn, source::Deletion::Permanent);
        let ended = files.map(|_| {
            let Msg::Replaced(_, path, r) = rx.recv_timeout(crate::test_wait::limit(60)).unwrap() else { panic!("another message") };
            (path, r.map_err(|e| e.0))
        });
        let gone = Err(crate::mtp::DISCONNECTED);
        assert_eq!(ended, [(phone.path(files[0]), Ok(())), (phone.path(files[1]), gone), (phone.path(files[2]), gone)]);
        assert!(!phone.asked().is_empty() && phone.asked().iter().all(|a| a.ends_with("b.png")), "{:?}", phone.asked());
        assert_eq!(files.map(|f| std::fs::read(phone.file(f)).unwrap() == png), [false, true, true], "(turned, as it was, as it was)");
    }

    /// D434: Save on a picture and a video whose disk was unplugged says so, with the name of each; on
    /// ones deleted from a disk that is there, that they are not there. Made-up names.
    #[test]
    fn a_disk_unplugged_is_said_of_each_file() {
        let dir = std::env::temp_dir().join(format!("ecs-turn-unplugged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("disk")).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let op = source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let loader = Loader::new(rt.handle().clone(), op, "/".into(), tx, eframe::egui::Context::default());
        let turn = crate::transform::Turn::default().then(crate::transform::Op::Cw);
        let said = || {
            loader.replace(vec!["disk/a.png".into(), "disk/b.mp4".into()], turn, source::Deletion::Permanent);
            [(); 2].map(|()| {
                let Msg::Replaced(_, _, Err((id, detail))) = rx.recv_timeout(crate::test_wait::limit(60)).unwrap() else { panic!("another message") };
                ["en", "it"].map(|lang| crate::i18n::I18n::new(lang).error(id, &detail))
            })
        };
        let there = said();
        assert!(there.iter().flatten().all(|s| !s.contains("disconnected") && !s.contains("scollegato")), "{there:?}");
        crate::stick::pretend::pull(&dir.canonicalize().unwrap().join("disk"));
        let gone = said();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(gone, ["a.png", "b.mp4"].map(|n| [format!("\"{n}\": the disk was disconnected."), format!("\"{n}\": il disco è stato scollegato.")]));
    }
}
