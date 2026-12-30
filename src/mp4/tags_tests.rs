//! Tests of `mp4::tags`: files made box by box, and by FFmpeg, with made-up tags.

use super::*;
use crate::mp4::tests::{mp4_box, top_boxes};

fn tag(name: &str, value: &str) -> Tag {
    (name.to_string(), value.to_string())
}

fn key(name: &str, value: &str) -> Key {
    (name.as_bytes().to_vec(), text(value).unwrap())
}

/// A key whose value is a 32-bit float, as a phone writes the frame rate.
fn rate(name: &str) -> Key {
    (name.as_bytes().to_vec(), mp4_box(b"data", &[&23u32.to_be_bytes()[..], &[0; 4], &30f32.to_be_bytes()].concat()))
}

/// A track (`trak`) of a table of chunks: `stco` or `co64`.
fn trak(kind: &[u8; 4], offsets: &[u64]) -> Vec<u8> {
    let entries = offsets.iter().flat_map(|o| if kind == b"stco" { (*o as u32).to_be_bytes().to_vec() } else { o.to_be_bytes().to_vec() });
    let table = mp4_box(kind, &[&[0; 4][..], &(offsets.len() as u32).to_be_bytes(), &entries.collect::<Vec<u8>>()].concat());
    mp4_box(b"trak", &mp4_box(b"mdia", &mp4_box(b"minf", &mp4_box(b"stbl", &[mp4_box(b"stsz", &[0; 12]), table].concat()))))
}

/// The chunk offsets of the tracks of a `moov` (its content), and the kinds of their tables.
fn offsets(moov: &[u8]) -> Vec<(bool, Vec<u64>)> {
    let traks = kids(moov).unwrap().into_iter().filter(|k| &k.0 == b"trak");
    let stbl = |t: &[u8]| -> Vec<u8> { content(t, &[b"mdia", b"minf", b"stbl"]).unwrap().to_vec() };
    traks
        .map(|(_, whole, header)| {
            let s = stbl(&whole[header..]);
            match content(&s, &[b"co64"]) {
                Some(c) => (true, table(c, 8).unwrap().map(|e| u64_at(e, 0).unwrap()).collect()),
                None => (false, table(content(&s, &[b"stco"]).unwrap(), 4).unwrap().map(|e| u64::from(u32_at(e, 0).unwrap())).collect()),
            }
        })
        .collect()
}

#[test]
fn tags_as_ffmpeg_lists_them() {
    let text = ";FFMETADATA1\ntitle=Made-up\\; title \\= \\#1\\\\\ncomment=two\\\nlines\nempty=\n[STREAM]\ntitle=of a stream\n";
    assert_eq!(listed(text).unwrap(), [tag("title", "Made-up; title = #1\\"), tag("comment", "two\nlines"), tag("empty", "")]);
    assert_eq!(listed(";FFMETADATA1\n").unwrap(), []);
    assert_eq!((listed(""), listed("ffmpeg: no such file")), (None, None));
    assert_eq!(listed(";FFMETADATA1\ntitle=cut\\"), Some(Vec::new()));
}

/// The keys FFmpeg wrote, as the original has them and each in its place: once, or FFmpeg 9 reads
/// "title;title"; nothing of the original's container.
#[test]
fn each_tag_in_its_place() {
    let binary = (b"com.example.binary".to_vec(), mp4_box(b"data", &[0; 12]));
    let keys = vec![
        key("major_brand", "isom"),
        key("encoder", "Made-up 1"),
        key("ARTIST", "Nobody Fake"),
        key("title", "Made-up title"),
        key("comment", ""),
        key("creation_time", "2001-02-03T04:05:06Z"),
        key("location", "+01.2346+002.3457/"),
        key("com.android.version", "99"),
        key("com.android.capture.fps", "30"),
    ];
    // The original's: a number, a precise place, a title FFmpeg read otherwise, one it cannot read.
    let raw = vec![rate("com.android.capture.fps"), key("location", "+01.23456+002.34567/"), key("title", "Old made-up title"), binary.clone()];
    let keys = as_they_were(keys, raw);
    let (classic, others) = sorted(keys.clone(), true).unwrap();
    assert_eq!(classic, [(b"\xA9too", text("Made-up 1").unwrap()), (b"\xA9ART", text("Nobody Fake").unwrap()), (b"\xA9nam", text("Made-up title").unwrap())]);
    let left = vec![key("comment", ""), key("location", "+01.23456+002.34567/"), key("com.android.version", "99"), rate("com.android.capture.fps"), binary];
    assert_eq!(others, left);
    // Not in the header: the date stays a key, the first of one read twice.
    assert!(sorted(keys, false).unwrap().1.contains(&key("creation_time", "2001-02-03T04:05:06Z")));
    let twice = vec![key("creation_time", "2001-02-03T04:05:06.000000Z;2001-02-03T04:05:06Z")];
    assert_eq!(sorted(twice, false).unwrap().1, [key("creation_time", "2001-02-03T04:05:06.000000Z")]);
}

#[test]
fn keys_written_are_read_back() {
    let keys = vec![key("com.android.version", "99"), rate("com.android.capture.fps")];
    let meta = keys_box(&keys).unwrap();
    assert_eq!(keys_of(&meta), keys);
    // In the standard's form (version and flags first), in `udta`: as FFmpeg writes them.
    let udta = mp4_box(b"udta", &mp4_box(b"meta", &[&[0; 4][..], &meta[8..]].concat()));
    assert_eq!(keys_of(&udta), keys);
    // The classic tags are not keys.
    assert_eq!(keys_of(&mp4_box(b"udta", &classic_box(&[(b"\xA9nam", text("Made-up").unwrap())]).unwrap())), []);
}

/// The chunks after `moov` move by what it grows, those before it stay, and offsets past 4 GB get
/// 64 bits, which makes it grow more. The keys FFmpeg wrote in `udta` give way to the classic tags.
#[test]
fn chunks_follow_the_data() {
    let max = u64::from(u32::MAX);
    let old = [trak(b"stco", &[40, 5000]), trak(b"stco", &[max - 10, max]), trak(b"co64", &[30, 7000, max + 5])].concat();
    let end = 1000 + old.len() as u64 + 8;
    let new = with_boxes(&old, &[key("com.android.version", "99")], &[]).unwrap();
    let whole = placed(&new, (1000, end)).unwrap();
    let delta = whole.len() as u64 - (end - 1000);
    // The key, and four more bytes for each chunk of the second track.
    assert_eq!(delta, (new.len() - old.len()) as u64 + 8);
    assert_eq!(offsets(&whole[8..]), [(false, vec![40, 5000 + delta]), (true, vec![max - 10 + delta, max + delta]), (true, vec![30, 7000 + delta, max + 5 + delta])]);
    // `moov` last: no chunk after it, none moves.
    let (track, title) = (trak(b"stco", &[40, 5000]), [(b"\xA9nam", text("a").unwrap())]);
    let last = placed(&with_boxes(&track, &[], &title).unwrap(), (9000, 9000 + 8 + track.len() as u64)).unwrap();
    assert_eq!(offsets(&last[8..]), [(false, vec![40, 5000])]);
    // Smaller than it was: the chunks come nearer. What else is in `udta` stays.
    let written = mp4_box(b"meta", &[&[0; 4][..], &keys_box(&[key("title", "a"), key("major_brand", "isom")]).unwrap()[8..]].concat());
    let old = [track, mp4_box(b"udta", &[written, mp4_box(b"loci", b"made up")].concat())].concat();
    let new = with_boxes(&old, &[], &title).unwrap();
    let less = (old.len() - new.len()) as u64;
    let whole = placed(&new, (1000, 1008 + old.len() as u64)).unwrap();
    assert_eq!(offsets(&whole[8..]), [(false, vec![40, 5000 - less])]);
    let udta = content(&whole[8..], &[b"udta"]).unwrap();
    assert_eq!((keys_of(&whole[8..]), content(udta, &[b"loci"])), (vec![], Some(&b"made up"[..])));
    assert_eq!(kids(udta).unwrap().iter().filter(|b| &b.0 == b"meta").count(), 1);
}

/// An index that cannot be made again safely is refused: a chunk inside it, a table shorter than it
/// says, offsets of encrypted samples, a sum past 64 bits, a box cut off.
#[test]
fn unsafe_indexes_refused() {
    let grown = |moov: &[u8]| placed(&[moov, &mp4_box(b"udta", &[0; 20])].concat(), (100, 100 + 8 + moov.len() as u64));
    assert!(grown(&trak(b"stco", &[40])).is_some());
    assert_eq!(grown(&trak(b"stco", &[110])), None);
    assert_eq!(grown(&trak(b"co64", &[u64::MAX])), None);
    let short = mp4_box(b"stco", &[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 1]);
    let saio = mp4_box(b"saio", &[0; 12]);
    for stbl in [short, saio] {
        assert_eq!(grown(&mp4_box(b"trak", &mp4_box(b"mdia", &mp4_box(b"minf", &mp4_box(b"stbl", &stbl))))), None);
    }
    let whole = trak(b"stco", &[40]);
    assert_eq!(grown(&whole[..whole.len() - 1]), None);
}

/// Damaged boxes, cut at every byte or with one byte changed: an answer, never a panic.
#[test]
fn damaged_boxes_never_panic() {
    let moov = [trak(b"stco", &[40, 5000]), keys_box(&[key("com.android.version", "99"), rate("com.android.capture.fps")]).unwrap(), mp4_box(b"udta", &classic_box(&[(b"\xA9nam", text("a").unwrap())]).unwrap())].concat();
    let read = |b: &[u8]| {
        let _ = keys_of(b);
        let _ = dated(b);
        let _ = sorted(as_they_were(keys_of(b), keys_of(b)), false);
        let _ = with_boxes(b, &[key("a", "b")], &[(b"\xA9nam", text("a").unwrap())]).and_then(|m| placed(&m, (100, 100 + b.len() as u64)));
    };
    for i in 0..moov.len() {
        read(&moov[..i]);
        for v in [0, 1, 0x7F, 0xFF] {
            let mut b = moov.clone();
            b[i] = v;
            read(&b);
        }
    }
}

/// A folder of its own for the test `what`.
fn folder(what: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("eyecansee-mp4-tags-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Cancel, a file in fragments and one that is not an MP4: the file as it was, nothing beside it.
#[test]
fn not_written_leaves_the_file() {
    let dir = folder("left");
    let file = dir.join("a.mp4");
    let keep = |cancel: bool| keep(Path::new("no-such-program"), &file, &file, &[], false, &AtomicBool::new(cancel));
    let whole = |moov: &[u8]| [mp4_box(b"ftyp", b"isomisom"), mp4_box(b"moov", moov), mp4_box(b"mdat", &[7; 100])].concat();
    let written = |keys: &[Key]| mp4_box(b"udta", &mp4_box(b"meta", &[&[0; 4][..], &keys_box(keys).unwrap()[8..]].concat()));
    let tags = written(&[key("title", "Made-up title"), key("com.android.version", "99")]);
    let good = whole(&[trak(b"stco", &[1000]), tags.clone()].concat());
    let cases = [
        ("cancel", good.clone(), true),
        ("fragments", whole(&[mp4_box(b"mvex", &[0; 4]), tags.clone()].concat()), false),
        ("fragments after", [good.clone(), mp4_box(b"moof", &[0; 8])].concat(), false),
        ("done already", whole(&[keys_box(&[key("a", "b")]).unwrap(), tags].concat()), false),
        ("tags not read", whole(&trak(b"stco", &[1000])), false),
        ("not an MP4", b"made-up bytes, not a video".to_vec(), false),
        ("empty", Vec::new(), false),
    ];
    for (what, bytes, cancel) in cases {
        std::fs::write(&file, &bytes).unwrap();
        let r = keep(cancel);
        assert!(r.is_err(), "{what}: {r:?}");
        assert!(std::fs::read(&file).unwrap() == bytes, "{what}: the file changed");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "{what}: something left beside it");
    }
    // No title nor the like: not written again.
    let plain = whole(&[trak(b"stco", &[1000]), written(&[key("encoder", "Made-up 1"), key("com.android.version", "99")])].concat());
    std::fs::write(&file, &plain).unwrap();
    assert!(!keep(false).unwrap() && std::fs::read(&file).unwrap() == plain);
    std::fs::write(&file, &good).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    assert!(keep(false).unwrap());
    let new = std::fs::read(&file).unwrap();
    let (_, moov) = moov_of(&mut File::open(&file).unwrap()).unwrap().unwrap();
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&file).unwrap().permissions()) & 0o777, 0o600, "still the user's alone");
    let left = std::fs::read_dir(&dir).unwrap().count();
    std::fs::remove_dir_all(&dir).unwrap();
    let at = 1000 + new.len() as u64 - good.len() as u64;
    assert_eq!((keys_of(&moov[8..]), offsets(&moov[8..])), (vec![key("com.android.version", "99")], vec![(false, vec![at])]));
    assert!(new.ends_with(&good[good.len() - 108..]) && left == 1);
}

/// Audit N07.d4 (D508): a picture among the tags of a video goes when its frames are encoded again,
/// as in a photo changed, however it is kept: by the type of its value, by how it begins, in base64
/// in a text, in data that cannot be told, or cut to a text by FFmpeg. The other tags stay, and all of
/// them where no frame changes. The pictures are made-up bytes.
#[test]
fn a_converted_video_keeps_no_picture_in_its_tags() {
    let dir = folder("pictures");
    let (original, new) = (dir.join("a.mp4"), dir.join("b.mp4"));
    let data = |name: &str, kind: u32, value: &[u8]| (name.as_bytes().to_vec(), mp4_box(b"data", &[&kind.to_be_bytes()[..], &[0; 4], value].concat()));
    // The chunk before `moov`, in an `mdat`: it stays where it is whatever `moov` becomes.
    let file = |moov: &[u8]| [mp4_box(b"ftyp", b"isomisom"), mp4_box(b"mdat", &[7; 100]), mp4_box(b"moov", moov)].concat();
    let small = [key("com.android.version", "99"), rate("com.android.capture.fps"), data("com.example.small", 0, &[1, 2, 3])];
    let base64 = "QUJD".repeat(400);
    let pictures = [data("com.example.jpeg", 13, b"made up"), data("com.example.png", 14, b"made up"), data("com.example.bmp", 27, b"made up"), data("com.example.untold", 0, b"\xFF\xD8\xFF\xE0 made up"), data("com.example.long", 0, &[7; 1200]), key("com.example.text", &base64)];
    std::fs::write(&original, file(&[trak(b"stco", &[24]), keys_box(&[&small[..], &pictures].concat()).unwrap()].concat())).unwrap();
    // As FFmpeg writes it, in `udta`: only what it takes for a text, also of a picture it cannot read.
    let in_udta = |keys: &[Key]| mp4_box(b"udta", &mp4_box(b"meta", &[&[0; 4][..], &keys_box(keys).unwrap()[8..]].concat()));
    let written = [key("com.android.version", "99"), key("com.android.capture.fps", "30"), key("com.example.text", &base64), key("com.example.untold", "made up")];
    for title in [None, Some(key("title", "Made-up title"))] {
        for converted in [true, false] {
            let keys: Vec<Key> = title.iter().chain(&written).cloned().collect();
            std::fs::write(&new, file(&[trak(b"stco", &[24]), in_udta(&keys)].concat())).unwrap();
            keep(Path::new("no-such-program"), &original, &new, &[], converted, &AtomicBool::new(false)).unwrap();
            let (_, moov) = moov_of(&mut File::open(&new).unwrap()).unwrap().unwrap();
            assert_eq!(offsets(&moov[8..]), [(false, vec![24])]);
            let names: std::collections::BTreeSet<String> = keys_of(&moov[8..]).into_iter().map(|(n, _)| String::from_utf8(n).unwrap()).collect();
            let has = |n: &str| names.contains(n);
            assert!(has("com.android.version") && has("com.android.capture.fps"), "{names:?}");
            let kept: Vec<_> = ["jpeg", "png", "bmp", "untold", "long", "text"].into_iter().filter(|n| has(&format!("com.example.{n}"))).collect();
            if converted {
                assert!(kept.is_empty() && has("com.example.small"), "title {}: {names:?}", title.is_some());
            } else if title.is_some() {
                assert_eq!(kept.len(), 6, "{names:?}");
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The tags a phone, and the user, may have in a video: all made up.
const MADE_UP: [(&str, &str); 9] = [
    ("title", "Made-up title"),
    ("artist", "Nobody Fake"),
    ("comment", "Made-up; comment = #1"),
    ("creation_time", "2001-02-03T04:05:06Z"),
    ("location", "+01.23456+002.34567/"),
    ("com.android.version", "99"),
    ("com.apple.quicktime.make", "FakeMake"),
    ("com.apple.quicktime.location.ISO6709", "+01.23456+002.34567+003.4/"),
    ("com.example.made.up", "è"),
];

/// Every picture and sound of `file` decoded, as MD5s.
fn frames(file: &Path) -> String {
    let out = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(file).args(["-map", "0:v?", "-map", "0:a?", "-f", "framemd5", "-"]).output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{file:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// #457: a phone's video made again by FFmpeg as each job does, then `keep`, into every file of the kind, `moov`
/// first or last: the classic title, artist and comment File Explorer reads, every tag of the
/// original once, the same frames. Before, the classic ones were not there.
#[test]
fn both_kinds_in_the_new_files() {
    if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4", "aac"]) {
        return crate::test_skip::skip(&why);
    }
    let dir = folder("both");
    let ffmpeg = |args: &[String]| {
        let out = std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-y"]).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    };
    let mut clip: Vec<String> = ["-f", "lavfi", "-i", "testsrc=size=64x32:rate=25:duration=1", "-f", "lavfi", "-i", "sine=duration=1", "-c:v", "mpeg4", "-c:a", "aac"].map(String::from).to_vec();
    clip.extend(MADE_UP.iter().flat_map(|(k, v)| ["-metadata".to_string(), format!("{k}={v}")]));
    ffmpeg(&[clip.clone(), ["-movflags", "+use_metadata_tags", "phone.mp4"].map(String::from).to_vec()].concat());
    ffmpeg(&[clip, vec!["other.mkv".into()]].concat());
    let video = |container, encoder| crate::ffmpeg::Video { container, encoder, quality: crate::ffmpeg::Quality::Medium, audio: true, meta: true };
    let args = |v: &crate::ffmpeg::Video, from: &str, to: &str| crate::ffmpeg::args(v, crate::batch::Size::Same, false, Default::default(), false, (from, to), &["aac".into()], (&[tag("speed_top_kmh", "11")], &Default::default()));
    let jobs = [
        ("phone.mp4", "a.mp4", args(&video(0, "mpeg4"), "phone.mp4", "a.mp4")),
        ("phone.mp4", "b.mov", args(&video(3, "copy"), "phone.mp4", "b.mov")),
        ("phone.mp4", "c.mp4", crate::ffmpeg::without_faststart(args(&video(0, "copy"), "phone.mp4", "c.mp4"))),
        ("other.mkv", "d.mp4", args(&video(0, "copy"), "other.mkv", "d.mp4")),
        ("phone.mp4", "e.m4v", crate::audio_job::strip_args("phone.mp4", "e.m4v", true)),
        ("phone.mp4", "f.3gp", crate::audio_job::strip_args("phone.mp4", "f.3gp", true)),
        ("phone.mp4", "g.m4a", crate::audio_job::extract_args("phone.mp4", &["g.m4a".into()])),
    ];
    let mut wrong = Vec::new();
    for (from, to, a) in jobs {
        ffmpeg(&a);
        let (original, new) = (dir.join(from), dir.join(to));
        let (before, order) = (frames(&new), top_boxes(&new));
        // Added on the way by Convert alone.
        let extra: &[Tag] = if a.contains(&"speed_top_kmh=11".to_string()) { &[tag("speed_top_kmh", "11")] } else { &[] };
        assert!(keep(Path::new("ffmpeg"), &original, &new, extra, false, &AtomicBool::new(false)).unwrap(), "{to}");
        assert!(frames(&new) == before && top_boxes(&new) == order, "{to}: the frames or the boxes changed");
        let (_, moov) = moov_of(&mut File::open(&new).unwrap()).unwrap().unwrap();
        let ilst = content(&moov[8..], &[b"udta", b"meta"]).and_then(|m| content(&m[4..], &[b"ilst"])).unwrap_or_default();
        for (code, v) in [(b"\xA9nam", MADE_UP[0].1), (b"\xA9ART", MADE_UP[1].1), (b"\xA9cmt", MADE_UP[2].1)] {
            if content(ilst, &[code, b"data"]).and_then(|d| d.get(8..)) != Some(v.as_bytes()) {
                wrong.push(format!("{to}: no classic {v:?}"));
            }
        }
        let tags = read_tags(Path::new("ffmpeg"), &new).unwrap();
        for (k, v) in MADE_UP.iter().copied().chain(extra.iter().map(|(k, v)| (k.as_str(), v.as_str()))) {
            let got = value(&tags, k).unwrap_or("none");
            let same = match k {
                "creation_time" => got.starts_with("2001-02-03T04:05:06") && !got.contains(';'),
                // The box FFmpeg writes has four decimals.
                "location" => got.starts_with("+01.23") && !got.contains(';'),
                _ => got == v,
            };
            if !same {
                wrong.push(format!("{to}: {k} is {got:?}, not {v:?}"));
            }
        }
        // Once more: nothing to add.
        assert!(!keep(Path::new("ffmpeg"), &new, &new, &[], false, &AtomicBool::new(false)).unwrap_or(false), "{to}: written twice");
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every file of `EYECANSEE_TAGS_IN` copied into MP4 and MOV ("Same as the original"), without its
/// sound and its sound alone, into `EYECANSEE_TAGS_OUT`, as the program does; they stay there, to be
/// read with exiftool, ffprobe, players and Windows' File Explorer:
/// `EYECANSEE_TAGS_IN=<dir> EYECANSEE_TAGS_OUT=<dir> cargo test --release mp4_tags_live -- --ignored --nocapture`
#[test]
#[ignore = "videos of your own: EYECANSEE_TAGS_IN, EYECANSEE_TAGS_OUT"]
fn mp4_tags_live() {
    use crate::audio_job::AudioJob::{Extract, Strip};
    use crate::batch::{Dest, Job, Progress, run};
    crate::ffmpeg::start_copy_probe(|| {});
    while crate::ffmpeg::copy_probed().is_none() {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let store = |var: &str| crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&std::env::var(var).expect(var))).unwrap());
    let (from, to) = (store("EYECANSEE_TAGS_IN"), store("EYECANSEE_TAGS_OUT"));
    let names: Vec<String> = std::fs::read_dir(std::env::var("EYECANSEE_TAGS_IN").unwrap()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    let same = |container| Job { video: Some(crate::ffmpeg::Video { container, encoder: "copy", quality: crate::ffmpeg::Quality::Medium, audio: true, meta: true }), ..Default::default() };
    let jobs = [("mp4/", same(0)), ("mov/", same(3)), ("strip/", Job { audio: Some(Strip), ..Default::default() }), ("extract/", Job { audio: Some(Extract), ..Default::default() })];
    let rt = tokio::runtime::Runtime::new().unwrap();
    for (dir, job) in jobs {
        let p = std::sync::Arc::new(Progress::default());
        let start = std::time::Instant::now();
        rt.block_on(run(&from, names.clone(), Dest { op: to.clone(), dir: dir.into(), create: true, home: false }, job, p.clone()));
        println!("{dir}: {:.1} s, saved {:?}, failed {:?}", start.elapsed().as_secs_f32(), p.saved.lock().unwrap(), p.failed.lock().unwrap());
    }
}
