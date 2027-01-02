//! One picture of a Convert or Resize: read, unless too large for the memory, made away from the
//! runtime's threads (`convert_with`), and written under a free name. Moved out of `batch.rs` on
//! 2026-12-30, without changes.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::{END_MISSING, Job, META_TOO_LARGE, META_UNREAD, Progress, SKIP_TOO_LARGE, Size, convert_with, pages};
use crate::encode::Format;
use crate::encoders::LeftOut;
use crate::source::{self, Store};

/// `left` of the picture `name`, saved without its end, without what a JPEG has no room for or
/// without metadata that cannot be read, as the summary says it (`Progress::left_out_meta`).
pub(super) fn without(name: &str, left: LeftOut) -> impl Iterator<Item = (&'static str, String)> {
    let too_large = left.any().then(|| (META_TOO_LARGE, format!("{name} ({})", left.parts(crate::encoders::AND))));
    let named = |on: bool, id| on.then(|| (id, name.to_string()));
    [named(left.cut, END_MISSING), too_large, named(left.unread, META_UNREAD)].into_iter().flatten()
}

/// The picture `name` made by the job (new name, content, size of the original, what a JPEG
/// left out) written into `dest` of `out` under a name not `taken`, and counted in `p`, its bar up to
/// `end` meanwhile; `false` when it could not be, said in `p` too. `Err`: cancelled, nothing left of
/// it (CONFOT: on a slow stick a large picture went on for long, the bar still).
pub(super) async fn saved_picture(p: &Arc<Progress>, end: u32, (out, dest, taken): (&Store, &str, &mut HashSet<String>), name: &str, (new_name, data, before, left): (String, Vec<u8>, u64, LeftOut)) -> Result<bool, source::Error> {
    let stopped = || (crate::save_stop::STOPPED, String::new());
    if p.cancel.load(Ordering::Relaxed) {
        return Err(stopped());
    }
    let new_name = out.free_name(taken, &new_name);
    if let Err(e) = p.fits(&new_name) {
        p.failed.lock().unwrap().push(e);
        return Ok(false);
    }
    let (path, after, from) = (format!("{dest}{new_name}"), data.len() as u64, p.part.load(Ordering::Relaxed));
    // A name taken since the names were read, at the start (by another program or computer): not
    // written over, the picture goes under the first name free then (D17).
    let written = match out {
        // Given the whole file always, as `save_stop::write_beside`.
        Store::Mtp(_) => crate::replace::write_beside(out, &path, data).await,
        _ => {
            let data = bytes::Bytes::from(data);
            crate::replace::write_beside_from(out, &path, after, || crate::batch_files::pieces(data.clone(), p, (from, end))).await
        }
    };
    match written {
        Ok(to) => {
            taken.insert(source::name(&to).to_string());
            p.sized(Some(before), Some(after));
            p.saved.lock().unwrap().push(to);
            p.left_out_meta.lock().unwrap().extend(without(name, left));
            // A drawing with frames in place of some pictures (audit 15/12 M.3): the summary says it.
            if left.pictures {
                p.frames_only.lock().unwrap().push(name.to_string());
            }
            Ok(true)
        }
        Err(_) if p.cancel.load(Ordering::Relaxed) => Err(stopped()),
        Err(e) => {
            p.not_made(&[(out, &path)], e).await;
            Ok(false)
        }
    }
}

/// The job decodes its pictures at full resolution: not Copy with the metadata, nor Export
/// drawing (drawings have limits of their own). A picture too large for the memory is then left
/// out, told before it is decoded (`read_decoded`), unless opened anyway before.
pub(super) fn decodes(job: &Job) -> bool {
    !job.does_nothing() && job.drawing.is_none()
}

/// The bytes of the picture `path` that `job` decodes, unless too large for the memory
/// (`view_memory::read_unless_too_large`: over 32 MB from the start of its file when it can be,
/// `too_large`); all of it when opened anyway before (`view_memory::anyway`).
async fn read_decoded(op: &Store, path: &str, job: &Job) -> Result<Vec<u8>, crate::view_memory::NotRead> {
    if crate::view_memory::own_limits(path) || crate::view_memory::anyway(&job.base, path, false) {
        return op.read(path).await.map_err(crate::view_memory::NotRead::Failed);
    }
    let (name, ram) = (source::name(path), crate::thumb_memory::ram());
    crate::view_memory::read_unless_too_large(op, path, None, |bytes, size| too_large(job, (bytes, size, name), ram)).await
}

/// The bytes of the file `path`, which `job` does not decode (`decodes`), unless they alone are over
/// half of the memory: told by its size, none of it kept.
async fn read_whole(op: &Store, path: &str, job: &Job) -> Result<Vec<u8>, crate::view_memory::NotRead> {
    let (ram, anyway) = (crate::thumb_memory::ram(), crate::view_memory::anyway(&job.base, path, false));
    crate::view_memory::read_unless_too_large(op, path, None, |_, size| (!anyway && crate::thumb_memory::over_half(size, ram)).then_some(size)).await
}

/// The memory the picture `bytes` (the start of a file of `size` bytes, or all of it) needs for
/// `job`, when it is over half of `ram`: only turned, as `convert_with` turns it, so a JPEG turned
/// without re-encoding never (`save_back::turn_too_large`, Piero, 21/11/2026); else decoded whole.
pub(super) fn too_large(job: &Job, (bytes, size, name): (&[u8], u64, &str), ram: u64) -> Option<u64> {
    if job.format.is_none() && job.size == Size::Same {
        return crate::save_back::turn_too_large(bytes, size, name, job.turn, ram);
    }
    // An Ultra HDR photo that stays one: its gain map is decoded too (`ultrahdr::resized`).
    let hdr = job.format.is_none_or(|f| f == Format::Jpeg) && job.options.meta != crate::meta_strip::Keep::Nothing;
    let gain = if hdr { crate::save_back::gain_map_need(bytes) } else { 0 };
    crate::view_memory::estimate(bytes, size, name, crate::view_memory::Use::Whole).plus(gain).over_half(bytes.len(), size, name, ram)
}

/// A picture read for a job: a TIFF worked on page by page (`pages`), or the bytes of any other and
/// of its sidecar (#24).
type Read = Result<pages::Paged, (Vec<u8>, Option<Vec<u8>>)>;

/// The picture at `path` (named `name`) read for `job`, and the size of its file.
pub(super) async fn read_picture(op: &Store, path: &str, name: &str, job: &Arc<Job>) -> Result<(Read, u64), source::Error> {
    let read = match decodes(job) {
        true => read_decoded(op, path, job).await,
        false => read_whole(op, path, job).await,
    };
    let bytes = read.map_err(|e| match e {
        crate::view_memory::NotRead::TooLarge(_) => (SKIP_TOO_LARGE, name.to_string()),
        crate::view_memory::NotRead::Failed(e) => e,
    })?;
    let before = bytes.len() as u64;
    let sidecar = crate::sidecar::read(op, path).await.map(|s| s.xmp);
    let (n, j, anyway) = (name.to_string(), job.clone(), crate::view_memory::anyway(&job.base, path, false));
    let read = tokio::task::spawn_blocking(move || pages::Paged::of(bytes, &n, sidecar, &j, anyway)).await;
    read.map(|r| (r, before)).map_err(|e| crate::ffmpeg_files::failed(name, e.to_string()))
}

/// `work` on the picture at `path`, away from the runtime's threads: given `job` with the layers
/// shown of a drawing and whether it was opened anyway, and what reads the files beside it. Cancel
/// (`p`) also stops a HEIC encoded (#416) and a CAD model read, with its parts.
pub(super) async fn away<T: Send + 'static>(op: &Store, path: &str, job: &Job, p: &Arc<Progress>, work: impl FnOnce(&Job, crate::model::Sibling) -> Result<T, source::Error> + Send + 'static) -> Result<T, source::Error> {
    let mut j = job.clone();
    (j.shown, j.anyway) = (j.layers.get(path).cloned(), crate::view_memory::anyway(&j.base, path, false));
    let (sibling, local) = (crate::loader::siblings(op.clone(), path.to_string()), crate::occt::local(op, path));
    let (heic, cad) = (p.clone(), p.clone());
    let done = tokio::task::spawn_blocking(move || {
        let work = || crate::occt::from_file_as(local, crate::occt_engine::Use::Batch, || work(&j, &sibling));
        let work = || crate::occt_engine::stopping_when(move || cad.cancel.load(Ordering::Relaxed), work);
        crate::heic_write::stopping_when(move || heic.cancel.load(Ordering::Relaxed), work)
    })
    .await;
    done.unwrap_or_else(|e| Err(crate::ffmpeg_files::failed(source::name(path), e.to_string())))
}

/// The picture at `path` (named `name`) after `job`, written where `to` says and counted in `p`; a
/// TIFF of several pages page by page (`pages`). `Err`: nothing made of it.
pub(super) async fn picture(op: &Store, path: &str, name: String, job: &Arc<Job>, p: &Arc<Progress>, to: (&Store, &str, &mut HashSet<String>)) -> Result<(), source::Error> {
    let (read, before) = read_picture(op, path, &name, job).await?;
    let (bytes, sidecar) = match read {
        Ok(paged) => return pages::run(paged, job, p, to).await,
        Err(whole) => whole,
    };
    let n = name.clone();
    let (new_name, data, left) = if job.drawing.is_none() && job.does_nothing() {
        // Copied as it is (`convert_with`), without a second one in the memory.
        (n, bytes, LeftOut::default())
    } else {
        away(op, path, job, p, move |j, sibling| convert_with(&bytes, &n, j, sibling, sidecar.as_deref())).await?
    };
    saved_picture(p, 1000, to, &name, (new_name, data, before, left)).await.map(drop)
}
