use std::path::Path;

use super::{LIMIT, real_names};

use image::ImageFormat;

use crate::actions::Act;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::inside::tests::{gif, pages, still};
use crate::save_dialogs::plain;
use crate::save_back::pages::tests::assert_turned;
use crate::transform::{Op, Turn};

/// The start of a HEIC, and of a Canon RAW: enough to be told.
const HEIC: &[u8] = b"\0\0\0\x18ftypheic\0\0\0\0mif1heic";
const CR2: &[u8] = b"II*\0\x10\0\0\0CR\x02\0";

/// The grid on a folder of `files`, all of them chosen.
fn chosen(name: &str, files: &[(&str, &[u8])]) -> Harness {
    let dir = folder(name, &[]);
    for (file, bytes) in files {
        std::fs::write(dir.join(file), bytes).unwrap();
    }
    let mut h = Harness::new(&dir);
    h.keep_painted = true;
    h.until(|a| a.files().len() == files.len(), "the files listed");
    h.app.focus = crate::Focus::Grid;
    h.app.select_all();
    h.frame(Vec::new());
    h
}

/// A turn asked, until its question is open.
fn asked(h: &mut Harness) {
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.until(|a| a.batch_turn.is_some(), "the question of the turn");
    h.frame(Vec::new());
    h.frame(Vec::new());
}

/// The question says `id` about `n` images.
fn says(h: &Harness, id: &str, n: usize) -> bool {
    let text = plain(&h.app.i18n.t_args(id, &[("n", &n.to_string()), ("what", "images")]));
    // The first paragraph, each being painted by itself.
    h.painted.iter().any(|(t, _)| t.contains(text.trim().lines().next().unwrap()))
}

/// Its Yes clicked, until nothing is being saved.
fn confirmed(h: &mut Harness) {
    // The window has found its size and stays where it is.
    for _ in 0..4 {
        h.frame(Vec::new());
    }
    let yes = h.app.i18n.t("save-yes");
    let at = h.painted.iter().find(|(t, _)| *t == yes).expect("Yes").1.center();
    h.click(at);
    assert!(h.app.batch_turn.is_none(), "not confirmed: {:?}", h.painted);
    h.until(|a| a.saving.is_empty(), "saved");
}

fn size(dir: &Path, name: &str) -> (Option<ImageFormat>, u32, u32) {
    let bytes = std::fs::read(dir.join(name)).unwrap();
    let image = image::load_from_memory(&bytes).unwrap();
    (image::guess_format(&bytes).ok(), image.width(), image.height())
}

/// Piero, 12/12 (#440): a JPEG called ".heic" or ".nef" is turned from the grid as the others and
/// stays a JPEG; a HEIC and a RAW are left out, counted and said as before, not touched.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn told_by_content_not_by_name() {
    if own_folder("turn_look::tests::told_by_content_not_by_name") {
        return;
    }
    let (jpeg, png, tiff) = (still(ImageFormat::Jpeg), still(ImageFormat::Png), still(ImageFormat::Tiff));
    let mut h = chosen("turn-look", &[("a.heic", &jpeg), ("b.nef", &jpeg), ("c.jpg", &jpeg), ("d.tga", &png), ("e.heic", HEIC), ("f.cr2", CR2), ("g.nef", &tiff), ("h.dng", &tiff)]);
    asked(&mut h);
    assert!(says(&h, "batch-turn-confirm", 4) && says(&h, "batch-skipped", 4), "{:?}", h.painted);
    confirmed(&mut h);
    let dir = folder("turn-look", &[]);
    for (name, format) in [("a.heic", ImageFormat::Jpeg), ("b.nef", ImageFormat::Jpeg), ("c.jpg", ImageFormat::Jpeg), ("d.tga", ImageFormat::Png)] {
        assert_eq!(size(&dir, name), (Some(format), 16, 32), "{name}");
    }
    // A TIFF with the name of a RAW is taken for a RAW (the guide, Known limits).
    for (name, bytes) in [("e.heic", HEIC), ("f.cr2", CR2), ("g.nef", &tiff), ("h.dng", &tiff)] {
        assert!(std::fs::read(dir.join(name)).unwrap() == bytes, "{name} written");
    }

    // Only those: the question with nothing to turn, as before.
    let mut h = chosen("turn-look-none", &[("a.heic", HEIC), ("b.cr2", CR2)]);
    asked(&mut h);
    assert!(says(&h, "batch-none", 2), "{:?}", h.painted);
}

/// Files with the names of formats Save writes: the question at once, none of them read.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn right_names_not_read() {
    if own_folder("turn_look::tests::right_names_not_read") {
        return;
    }
    let mut h = chosen("turn-look-right", &[("a.jpg", &still(ImageFormat::Jpeg)), ("b.png", &still(ImageFormat::Png))]);
    let paths = h.app.grid_items(None);
    h.app.ask_batch_turn(&h.ctx.clone(), paths, Op::Cw);
    assert!(h.app.turn_look.is_none() && h.app.batch_turn.is_some());
}

/// A file that cannot be read is not what its name says: it stays among those to change, is not
/// written, and the message at the end has it among the errors, with why.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn not_read_is_an_error() {
    if own_folder("turn_look::tests::not_read_is_an_error") {
        return;
    }
    let jpeg = still(ImageFormat::Jpeg);
    let mut h = chosen("turn-look-gone", &[("a.heic", &jpeg), ("b.heic", &jpeg)]);
    let dir = folder("turn-look-gone", &[]);
    // The thumbnails first: one read after its file is gone opens "File removed" over the question.
    h.until(|a| (0..2).all(|i| a.thumbs.contains_key(&i)), "the thumbnails");
    // Gone since it was chosen.
    let paths = h.app.grid_items(None);
    std::fs::remove_file(dir.join("b.heic")).unwrap();
    h.until(|a| a.files().len() == 1, "the folder read again");
    let names = h.app.rt.block_on(real_names(&h.app.loader.as_ref().unwrap().store(), paths.clone(), LIMIT));
    assert_eq!(names.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(), paths[..1]);
    // As known from before, when it was a HEIC: not trusted either.
    h.app.real_names.insert(paths[1].clone(), paths[1].clone());
    h.app.ask_batch_turn(&h.ctx.clone(), paths, Op::Cw);
    let number = h.app.turn_look.as_ref().unwrap().number;
    h.app.on_turn_looked(number, names);
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(says(&h, "batch-turn-confirm", 2) && !says(&h, "batch-skipped", 1), "{:?}", h.painted);
    confirmed(&mut h);
    let told = told(&h);
    println!("{told}");
    let errors = plain(&h.app.i18n.t_args("summary-errors", &[("n", "1")]));
    assert!(told.contains(&format!("{errors}\n- b.heic: ")) && !told.contains(&h.app.i18n.t("batch-skipped-format")), "{told}");
    assert!(size(&dir, "a.heic") == (Some(ImageFormat::Jpeg), 16, 32) && !dir.join("b.heic").exists());
}

/// Too long to look into them all (`LIMIT`): the question with what is known by then.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn question_after_the_limit() {
    if own_folder("turn_look::tests::question_after_the_limit") {
        return;
    }
    let mut h = chosen("turn-look-slow", &[("a.heic", HEIC), ("b.heic", &still(ImageFormat::Jpeg))]);
    let paths = h.app.grid_items(None);
    // A read that does not end, beside one that does (until 16/12 a FIFO, now not read: D1).
    let slow = format!("{}-never.heic", paths[0].trim_end_matches(".heic"));
    crate::source::store_tests::NEVER_READ.lock().unwrap().push(slow.clone());
    let store = h.app.loader.as_ref().unwrap().store();
    // Its clock stands still while a file is read: the limit comes once the other one is known,
    // however slow the disk, and nothing but the read that does not end is left.
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().start_paused(true).build().unwrap();
    let known = rt.block_on(async {
        let start = tokio::time::Instant::now();
        let known = real_names(&store, vec![slow, paths[1].clone()], LIMIT).await;
        assert!(start.elapsed() >= LIMIT && start.elapsed() < LIMIT * 2, "waited {:?}", start.elapsed());
        known
    });
    assert!(known.len() == 1 && known[0].0 == paths[1], "{known:?}");
    h.app.ask_batch_turn(&h.ctx.clone(), paths, Op::Cw);
    let number = h.app.turn_look.as_ref().unwrap().number;
    h.app.on_turn_looked(number, Vec::new());
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(says(&h, "batch-turn-confirm", 2), "{:?}", h.painted);
    confirmed(&mut h);
    let dir = folder("turn-look-slow", &[]);
    assert_eq!(std::fs::read(dir.join("a.heic")).unwrap(), HEIC);
    assert_eq!(size(&dir, "b.heic"), (Some(ImageFormat::Jpeg), 16, 32));
    assert!(told(&h).contains(&part(&h, "batch-skipped-format", &["a.heic"])), "{}", told(&h));
}

/// The message at the end of a turn.
fn told(h: &Harness) -> String {
    plain(&h.app.notice.as_ref().expect("the message at the end").text)
}

/// The part of `told` that says `why` of the images `names` left out.
fn part(h: &Harness, why: &str, names: &[&str]) -> String {
    let n = names.len().to_string();
    let say = |id| plain(&h.app.i18n.t_args(id, &[("n", &n)]));
    format!("{}\n- {}\n\n{}", say("batch-skipped-heading"), names.join("\n- "), say(why))
}

/// Turns the files from the grid, up to Yes: those of `left` stay byte for byte as they were,
/// the others are turned and stay JPEG, or a TIFF with all its pages turned (#439). Gives the app
/// with the message at the end.
fn turned_but(name: &str, files: &[(&str, &[u8])], left: &[&str]) -> Harness {
    let mut h = chosen(name, files);
    asked(&mut h);
    confirmed(&mut h);
    let dir = folder(name, &[]);
    for (file, bytes) in files {
        if left.contains(file) {
            assert!(std::fs::read(dir.join(file)).unwrap() == *bytes, "{name}: {file} written");
        } else if crate::tiff_file::is_paged(bytes, file) {
            assert_turned(bytes, &std::fs::read(dir.join(file)).unwrap(), Turn::default().then(Op::Cw), None);
        } else {
            assert_eq!(size(&dir, file), (Some(ImageFormat::Jpeg), 16, 32), "{name}: {file}");
        }
    }
    h
}

/// Piero, 12/12 (#440): the other way round, from the grid to the file on the disk. Files called
/// ".jpg" that are not: told only after Yes, left as they are, each with its true reason; alone,
/// and among JPEGs, which are turned. A video too.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn called_jpg_and_not_written() {
    if own_folder("turn_look::tests::called_jpg_and_not_written") {
        return;
    }
    let (jpeg, pages, gif, video) = (still(ImageFormat::Jpeg), pages(), gif(), crate::mp4::tests::video(160, 90));
    const FORMAT: &str = "batch-skipped-format";
    const INSIDE: &str = "batch-skipped-why";
    for (what, bytes, why) in [("heic", HEIC, FORMAT), ("raw", CR2, FORMAT), ("video", &video, FORMAT), ("gif", &gif, INSIDE)] {
        let h = turned_but(&format!("turn-jpg-{what}"), &[("a.jpg", bytes)], &["a.jpg"]);
        assert!(told(&h).ends_with(&part(&h, why, &["a.jpg"])), "{what}: {}", told(&h));
    }
    let files: [(&str, &[u8]); 7] = [("a.jpg", &jpeg), ("gif.jpg", &gif), ("heic.jpg", HEIC), ("pages.jpg", &pages), ("raw.jpg", CR2), ("video.jpg", &video), ("z.jpg", &jpeg)];
    let h = turned_but("turn-jpg-mixed", &files, &["gif.jpg", "heic.jpg", "raw.jpg", "video.jpg"]);
    let told = told(&h);
    assert!(told.contains(&part(&h, INSIDE, &["gif.jpg"])) && told.contains(&part(&h, FORMAT, &["heic.jpg", "raw.jpg", "video.jpg"])), "{told}");
}

/// What every file is, is looked at before it is written, also when nothing was looked into
/// before the question (here asked directly), whatever the names.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn always_looked_at_before_writing() {
    if own_folder("turn_look::tests::always_looked_at_before_writing") {
        return;
    }
    let (jpeg, pages) = (still(ImageFormat::Jpeg), pages());
    let dir = folder("turn-look-direct", &[]);
    let files: [(&str, &[u8]); 8] = [("a.jpg", HEIC), ("b.heic", HEIC), ("c.heic", &jpeg), ("d.heic", &pages), ("e.png", CR2), ("f.tga", b"nothing known"), ("g.webp", b"nothing known"), ("h.cr2", &jpeg)];
    let mut h = chosen("turn-look-direct", &files);
    h.app.batch_turn = Some((h.app.grid_items(None), Op::Cw));
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(says(&h, "batch-turn-confirm", files.len()), "{:?}", h.painted);
    confirmed(&mut h);
    for (file, bytes) in files {
        match bytes == jpeg {
            true => assert_eq!(size(&dir, file), (Some(ImageFormat::Jpeg), 16, 32), "{file}"),
            // A TIFF of several pages, all of them turned (#439).
            false if bytes == pages => assert_turned(bytes, &std::fs::read(dir.join(file)).unwrap(), Turn::default().then(Op::Cw), None),
            false => assert!(std::fs::read(dir.join(file)).unwrap() == bytes, "{file} written"),
        }
    }
    let told = told(&h);
    assert!(told.contains(&part(&h, "batch-skipped-format", &["a.jpg", "b.heic", "e.png", "f.tga", "g.webp"])), "{told}");
}

/// Whether FFmpeg can make and turn a video here; if not, the test is skipped.
fn no_ffmpeg() -> bool {
    let why = crate::test_skip::ffmpeg_lacks(&["libx264"]);
    if let Some(why) = &why {
        crate::test_skip::skip(why);
    }
    why.is_some()
}

/// Pictures with the name of a video, beside a video: FFmpeg wrote a video over the photo. Turned
/// as pictures, in their format, a TIFF of several pages with all of them; a HEIC left as it is,
/// with its reason. Without the ".mkv" where the FFmpeg is too old for one: its download is offered first.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn pictures_called_as_videos() {
    if own_folder("turn_look::tests::pictures_called_as_videos") || no_ffmpeg() {
        return;
    }
    let (jpeg, tiff, pages) = (still(ImageFormat::Jpeg), still(ImageFormat::Tiff), pages());
    let dir = folder("turn-videos", &[]);
    let clip = dir.join("video.mp4");
    let args = ["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=64x32:rate=5:duration=1", "-c:v", "libx264"];
    assert!(std::process::Command::new("ffmpeg").args(args).arg(&clip).status().unwrap().success());
    let before = std::fs::read(&clip).unwrap();
    let turned: [(&str, &[u8], ImageFormat); 5] = [("photo.mkv", &jpeg, ImageFormat::Jpeg), ("photo.mov", &jpeg, ImageFormat::Jpeg), ("photo.mp4", &jpeg, ImageFormat::Jpeg), ("scan.mkv", &tiff, ImageFormat::Tiff), ("scan.mov", &tiff, ImageFormat::Tiff)];
    let left: [(&str, &[u8]); 3] = [("heic.mkv", HEIC), ("heic.mov", HEIC), ("heic.mp4", HEIC)];
    let several: [(&str, &[u8]); 3] = [("pages.mkv", &pages), ("pages.mov", &pages), ("pages.mp4", &pages)];
    let here = |name: &str| crate::test_skip::ffmpeg_turns(name);
    let (turned, left) = (turned.into_iter().filter(|t| here(t.0)), left.into_iter().filter(|l| here(l.0)));
    let (turned, left): (Vec<_>, Vec<_>) = (turned.collect(), left.collect());
    let several: Vec<_> = several.into_iter().filter(|s| here(s.0)).collect();
    let files: Vec<(&str, &[u8])> = turned.iter().map(|(n, b, _)| (*n, *b)).chain(left.clone()).chain(several.clone()).chain([("video.mp4", before.as_slice())]).collect();
    let mut h = chosen("turn-videos", &files);
    asked(&mut h);
    confirmed(&mut h);
    for (name, before, format) in &turned {
        // A TIFF keeps its data, turned by its Orientation tag (TIFF1).
        if *format == ImageFormat::Tiff {
            assert_turned(before, &std::fs::read(dir.join(name)).unwrap(), Turn::default().then(Op::Cw), None);
        } else {
            assert_eq!(size(&dir, name), (Some(*format), 16, 32), "{name}");
        }
    }
    for (name, bytes) in &left {
        assert!(std::fs::read(dir.join(name)).unwrap() == *bytes, "{name} written");
    }
    for (name, before) in &several {
        assert_turned(before, &std::fs::read(dir.join(name)).unwrap(), Turn::default().then(Op::Cw), None);
    }
    let after = std::fs::read(&clip).unwrap();
    assert!(after != before && after[4..8] == *b"ftyp", "the video not turned");
    let told = told(&h);
    let names = left.iter().map(|l| l.0).collect::<Vec<_>>();
    assert!(told.contains(&part(&h, "batch-skipped-format", &names)), "{told}");
}

/// The same from the viewer: turned, then Save.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn pictures_called_as_videos_in_the_viewer() {
    if own_folder("turn_look::tests::pictures_called_as_videos_in_the_viewer") || no_ffmpeg() {
        return;
    }
    let (jpeg, tiff, pages) = (still(ImageFormat::Jpeg), still(ImageFormat::Tiff), pages());
    let saved = [("photo.mp4", &jpeg[..], Ok(ImageFormat::Jpeg)), ("scan.mov", &tiff, Ok(ImageFormat::Tiff)), ("heic.mov", HEIC, Err("save-format")), ("pages.mov", &pages, Ok(ImageFormat::Tiff))];
    for (name, bytes, saved) in saved {
        let at = format!("turn-viewer-{name}");
        let mut h = chosen(&at, &[(name, bytes)]);
        h.app.activate(0);
        h.frame(Vec::new());
        h.app.turn = crate::transform::Turn::default().then(Op::Cw);
        // FFmpeg not known yet: Save goes on by itself once it is.
        h.app.ask_save();
        h.until(|a| a.save_ready.is_some() || a.notice.is_some(), "Save ready, or why not");
        h.frame(Vec::new());
        h.frame(Vec::new());
        let file = folder(&at, &[]);
        match saved {
            Ok(format) => {
                let yes = h.app.i18n.t("save-yes");
                let at = h.painted.iter().find(|(t, _)| *t == yes).expect("Yes").1.center();
                h.click(at);
                h.until(|a| a.saving.is_empty() && a.save_ready.is_none(), "saved");
                // A TIFF by its Orientation tag; of several pages, the one shown.
                if format == ImageFormat::Tiff {
                    assert_turned(bytes, &std::fs::read(file.join(name)).unwrap(), Turn::default().then(Op::Cw), Some(0));
                    continue;
                }
                assert_eq!(size(&file, name), (Some(format), 16, 32), "{name}");
            }
            Err(why) => {
                assert_eq!(told(&h), plain(&h.app.i18n.t_args(why, &[("name", name), ("detail", name)])), "{name}");
                assert!(std::fs::read(file.join(name)).unwrap() == bytes, "{name} written");
            }
        }
    }
}

/// The answer that comes after the user went on to something else asks nothing: other files
/// chosen, the viewer, another folder, another turn asked.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn no_question_over_something_else() {
    if own_folder("turn_look::tests::no_question_over_something_else") {
        return;
    }
    let jpeg = still(ImageFormat::Jpeg);
    let files: [(&str, &[u8]); 2] = [("a.heic", &jpeg), ("b.jpg", &jpeg)];
    let elsewhere = folder("turn-look-elsewhere", &["z.png"]);
    for what in ["nothing", "chosen", "viewer", "folder"] {
        let mut h = chosen(&format!("turn-look-{what}"), &files);
        let (ctx, paths) = (h.ctx.clone(), h.app.grid_items(None));
        h.app.ask_batch_turn(&ctx, paths, Op::Cw);
        let number = h.app.turn_look.as_ref().unwrap().number;
        match what {
            "chosen" => h.app.marked.clear(),
            "viewer" => h.app.activate(1),
            "folder" => h.app.open_source(&ctx, &format!("{}/", elsewhere.display())),
            _ => {}
        }
        h.app.on_turn_looked(number, Vec::new());
        assert_eq!(h.app.batch_turn.is_some(), what == "nothing", "{what}");
        assert!(h.app.turn_look.is_none(), "{what}");
    }
    // Another turn asked: only its own answer counts.
    let mut h = chosen("turn-look-twice", &files);
    let (ctx, paths) = (h.ctx.clone(), h.app.grid_items(None));
    h.app.ask_batch_turn(&ctx, paths.clone(), Op::Cw);
    let first = h.app.turn_look.as_ref().unwrap().number;
    h.app.ask_batch_turn(&ctx, paths, Op::FlipH);
    h.app.on_turn_looked(first, Vec::new());
    assert!(h.app.batch_turn.is_none() && h.app.turn_look.is_some());
    h.until(|a| a.batch_turn.is_some(), "the question of the second");
    assert_eq!(h.app.batch_turn.as_ref().unwrap().1, Op::FlipH);
}
