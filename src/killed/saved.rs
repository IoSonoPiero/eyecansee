//! Save, Save as…, Save of a PDF and Convert killed halfway.

use std::path::Path;
use std::sync::Arc;

use super::{BIG, Op, made_up, put, store};
use crate::save_left::Goes;
use crate::source::Deletion;

fn block_on<T>(work: impl Future<Output = T>) -> T {
    tokio::runtime::Runtime::new().unwrap().block_on(work)
}

/// Taken an hour ago. On FAT one saved within 2 seconds of its date has that of the copy made of it, which then may be a
/// second name of its bytes, and stays hidden (`fat_names::shared`).
fn photo(dir: &Path) {
    put(dir, &[("p/a.jpg", 1, 900_000)]);
    let taken = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    crate::source::set_modified(&dir.join("p/a.jpg"), taken).unwrap();
}

/// What the Options say for `how`; `TrashFolder` itself, which on a disk of Linux no Option gives, and
/// elsewhere "for good" itself: an original in doubt goes to a trash, never that of the user.
fn options(how: Deletion) -> Goes {
    let remote = crate::settings::RemoteDelete::default();
    match how {
        Deletion::TrashFolder => Goes::Into(how),
        Deletion::Permanent if !cfg!(target_os = "linux") => Goes::Into(how),
        _ => Goes::AsSet { local_permanent: how == Deletion::Permanent, remote },
    }
}

/// The photo saved over itself, the original going `how`.
fn save(dir: &Path, how: Deletion) {
    block_on(crate::replace::replace_seen(&store(dir), "p/a.jpg", made_up(2, BIG), how, false, None)).unwrap();
}

#[test]
fn save_with_the_original_to_the_trash_folder() {
    Op::new("killed::saved::save_with_the_original_to_the_trash_folder", photo, |dir| save(dir, Deletion::TrashFolder)).sent(options(Deletion::TrashFolder)).killed_at_each_moment();
}

/// NOMTAG: a photo of 245 bytes, whose name the hidden ones hold only the beginning of, and no note of
/// it left: with neither the photo nor its name there, the original is seen again by what its hidden
/// name holds, its extension too. In letters that every disk takes: a FAT one mounted without `utf8` refuses
/// "é" (that no letter is cut in two: `trash::tests::a_cut_original_keeps_its_extension`).
#[test]
fn save_of_a_long_name_with_no_note_left() {
    fn long() -> String {
        format!("p/a{}.jpg", "bc".repeat(120))
    }
    let photo = |dir: &Path| put(dir, &[(long().as_str(), 1, 900_000)]);
    let work = |dir: &Path| block_on(crate::replace::replace_seen(&store(dir), &long(), made_up(2, BIG), Deletion::TrashFolder, false, None)).unwrap();
    // The beginning, the hash of the whole name, the extension.
    let untold = Some(format!("p/a{}b~b9bc0731.jpg", "bc".repeat(110)));
    Op { untold, ..Op::new("killed::saved::save_of_a_long_name_with_no_note_left", photo, work) }.sent(options(Deletion::TrashFolder)).killed_at_each_moment();
}

/// Not on Windows nor macOS, where it would be the trash of the user.
#[cfg(target_os = "linux")]
#[test]
fn save_with_the_original_to_the_system_trash() {
    Op::new("killed::saved::save_with_the_original_to_the_system_trash", photo, |dir| save(dir, Deletion::SystemTrash)).sent(options(Deletion::SystemTrash)).killed_at_each_moment();
}

/// The same on a disk without hard links (FAT), where the original waits as a copy.
#[cfg(target_os = "linux")]
#[test]
fn save_with_the_original_to_the_system_trash_without_links() {
    let work = |dir: &Path| {
        crate::source::NO_LINKS.store(true, std::sync::atomic::Ordering::Relaxed);
        save(dir, Deletion::SystemTrash);
    };
    Op::new("killed::saved::save_with_the_original_to_the_system_trash_without_links", photo, work).sent(options(Deletion::SystemTrash)).killed_at_each_moment();
}

#[test]
fn save_with_the_original_deleted_for_good() {
    Op::new("killed::saved::save_with_the_original_deleted_for_good", photo, |dir| save(dir, Deletion::Permanent)).sent(options(Deletion::Permanent)).killed_at_each_moment();
}

/// As the pages of a PDF are saved: read again first, the original only to its trash.
#[test]
fn save_a_pdf() {
    let work = |dir: &Path| {
        let still: crate::replace::Still = Arc::new(|_| Ok(()));
        block_on(crate::replace::replace_pdf(&store(dir), "p/a.pdf", made_up(2, BIG).into(), Deletion::TrashFolder, still)).unwrap();
    };
    Op::new("killed::saved::save_a_pdf", |dir| put(dir, &[("p/a.pdf", 1, 900_000)]), work).sent(options(Deletion::TrashFolder)).killed_at_each_moment();
}

#[test]
fn save_as() {
    let work = |dir: &Path| {
        block_on(crate::save_stop::write_beside(&store(dir), "p/a (2).jpg", made_up(2, 300_000), &Default::default())).unwrap();
    };
    Op::new("killed::saved::save_as", photo, work).killed_at_each_moment();
}

/// A picture that makes files of more than one piece.
fn picture(dir: &Path) {
    std::fs::create_dir_all(dir.join("p")).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    let noise = image::RgbImage::from_raw(640, 480, made_up(1, 640 * 480 * 3)).unwrap();
    noise.save(dir.join("p/a.png")).unwrap();
}

fn convert(dir: &Path, name: &str, job: crate::batch::Job) {
    let p = Arc::new(crate::batch::Progress::default());
    let op = store(dir);
    let to = crate::batch::Dest { op: op.clone(), dir: "out/".into(), create: false, home: false };
    block_on(crate::batch::run(&op, vec![format!("p/{name}")], to, job, p.clone()));
    assert_eq!((p.saved.lock().unwrap().len(), p.failed.lock().unwrap().clone()), (1, Vec::new()));
}

#[test]
fn convert_a_picture() {
    let work = |dir: &Path| convert(dir, "a.png", crate::batch::Job { format: Some(crate::encode::Format::Bmp), ..Default::default() });
    Op::new("killed::saved::convert_a_picture", picture, work).killed_at_each_moment();
}

/// A model with a picture exported as OBJ: the picture and the `.mtl` never stay there while the
/// model is still to be written.
#[test]
fn export_a_model() {
    use crate::model_export::{Kind, export, tests::pictured};
    fn model(dir: &Path) {
        std::fs::create_dir_all(dir.join("p")).unwrap();
        std::fs::write(dir.join("p/m.glb"), export(&pictured(), Kind::Glb)).unwrap();
    }
    fn work(dir: &Path) {
        let jobs = vec![("p/m.glb".to_string(), "p/m.obj".to_string())];
        block_on(crate::model_export_job::run(store(dir), jobs, Kind::Obj, Default::default(), |r| assert!(r.is_ok(), "{r:?}")));
    }
    Op { main: Some("p/m.obj"), ..Op::new("killed::saved::export_a_model", model, work) }.killed_at_each_moment();
}

/// FFmpeg is killed with the program: left alone it could still end the file.
#[test]
#[ignore = "needs FFmpeg"]
fn convert_a_video_live() {
    fn clip(dir: &Path) {
        std::fs::create_dir_all(dir.join("p")).unwrap();
        std::fs::create_dir_all(dir.join("out")).unwrap();
        // Exactly the same at each run, for its content to be compared.
        let args = ["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=640x480:rate=25:duration=4", "-c:v", "mpeg4", "-q:v", "2", "-threads", "1", "-fflags", "+bitexact", "p/v.mp4"];
        assert!(crate::ffmpeg::command(Path::new("ffmpeg")).current_dir(dir).args(args).status().unwrap().success());
    }
    fn work(dir: &Path) {
        crate::ffmpeg::start_probe(|| {});
        crate::test_wait::Wait::new().until("FFmpeg looked at", || crate::ffmpeg::probed().is_some());
        let video = crate::ffmpeg::Video { container: 0, encoder: "copy", quality: crate::ffmpeg::Quality::Medium, audio: true, meta: true };
        convert(dir, "v.mp4", crate::batch::Job { video: Some(video), ..Default::default() });
    }
    if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4"]) {
        return crate::test_skip::skip(&why);
    }
    Op::new("killed::saved::convert_a_video_live", clip, work).killed_at_each_moment();
}
