//! The depth of SVGs, read by usvg with recursions on threads of 2 MiB (audit 27/11, DS2): an SVG
//! nested too deep is refused before usvg reads it, an SVG embedded in it too deep left out.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use resvg::usvg;

use super::svg_depth::{Work, svg_work};

/// The deepest nesting of elements an SVG may have, its root counted (audit 27/11, DS2). usvg
/// reads the elements by recursion on the program's threads, which have 2 MiB of stack: groups
/// up to 1024 levels, the spans of a text with no limit. In a build with the checks of the tests,
/// 700 nested groups or 400 spans overflowed it. An overflowed stack aborts
/// the whole program. 10,095 SVGs of a Fedora system nest at most 16 levels deep.
pub(super) const SVG_MAX_DEPTH: usize = 128;

/// The most text the SVGs of one file may unzip to, all together, is `SVG_UNZIPPED_PER_BYTE`
/// times the file, and at least `SVG_UNZIPPED_FLOOR`: the file's own, if it is an SVGZ, and those
/// of the gzipped SVGs inside it, by data addresses (audit 15/12, S.2). gzip shrinks a text up to
/// about 1000 times: a file of a few MB unzipped to GB, already for its thumbnail, and a small SVG
/// can carry hundreds of them. Within these, an SVGZ holds no more than an SVG 16 times its size
/// (an SVG's text shrinks about 3 to 10 times in a gzip [Inference]).
pub(super) const SVG_UNZIPPED_PER_BYTE: usize = 16;
pub(super) const SVG_UNZIPPED_FLOOR: usize = 16 << 20;

/// The most nodes (elements, texts, comments) the XML of an SVG may have (audit 15/12, S.2). usvg
/// refuses one of more than 1,000,000 elements, but only once the whole XML is parsed, about 160
/// bytes a node: 63 MiB of `<g/>` held 2 GB. Three times usvg's: between the elements of an SVG
/// written in lines there are texts of spaces; the 10,314 SVGs of a Fedora system have at most
/// 2,664 nodes, at most 2.2 for each element.
pub(super) const SVG_MAX_NODES: u32 = 3_000_000;

/// What a reference to an entity counts at least in what an SVG's entities make (`entities_made`):
/// roxmltree keeps each piece of a text by itself until the text ends, 24 bytes besides its letters.
const ENTITY_LEAST: usize = 32;

/// The most bytes usvg may make to read the SVGs of one file, all together, beyond what each of their
/// elements makes once (audit 0.80.0, E.16, E.17, E.20): the copies by `<use>`, markers, masks and
/// filters, and those of the values of a style sheet. This, and `SVG_UNZIPPED_PER_BYTE` times the file.
/// Markers of 100 vertices one in the other made 100 times more at each, from a file of a few KB.
/// The SVGs of a Fedora system make at most 0.5 MB more.
pub(super) const SVG_MADE_FLOOR: usize = 512 << 20;

/// The most times usvg, and resvg after, may go through the elements of the SVGs of one file: once,
/// and again each time a pattern, a mask or a clip path is used (E.16), with the letters of the texts
/// laid out (E.34). The SVGs of a Fedora system take at most 2,200; a hatch of 100 elements on
/// 10,000 shapes, a million.
pub(super) const SVG_MOST_PASSES: usize = 16 << 20;

/// What the SVGs of one file may still make beyond its own bytes, all together: text unzipped, and
/// text its entities put in place of their names (audit 0.80.0, N25.1). An entity is copied at each
/// reference, with no limit in roxmltree: one of 1 MB named 100,000 times, in a file of 1.4 MB,
/// asked for 100 GB, already for its thumbnail. Each may be `SVG_UNZIPPED_PER_BYTE` times the file, and
/// at least `SVG_UNZIPPED_FLOOR`: the SVGs of Illustrator, whose paths name their style by an
/// entity, make about 3 times their text. `made`: `SVG_MADE_FLOOR`; `passes`: `SVG_MOST_PASSES`.
struct Left {
    unzipped: AtomicUsize,
    entities: AtomicUsize,
    made: AtomicUsize,
    passes: AtomicUsize,
}

#[cfg(test)]
thread_local! {
    /// Tests only: `SVG_MADE_FLOOR` on this thread, lower.
    static MADE_FLOOR: std::cell::Cell<usize> = const { std::cell::Cell::new(SVG_MADE_FLOOR) };
}

impl Left {
    fn of(file: usize) -> Self {
        let most = || AtomicUsize::new(file.saturating_mul(SVG_UNZIPPED_PER_BYTE).max(SVG_UNZIPPED_FLOOR));
        #[cfg(not(test))]
        let floor = SVG_MADE_FLOOR;
        #[cfg(test)]
        let floor = MADE_FLOOR.get();
        let made = AtomicUsize::new(file.saturating_mul(SVG_UNZIPPED_PER_BYTE).saturating_add(floor));
        Left { unzipped: most(), entities: most(), made, passes: AtomicUsize::new(SVG_MOST_PASSES) }
    }

    /// `n` taken from what is `left`, if it is there, or the error usvg gives for too many nodes.
    fn take(left: &AtomicUsize, n: usize) -> std::result::Result<(), usvg::Error> {
        let after = left.load(Relaxed).checked_sub(n).ok_or(usvg::roxmltree::Error::NodesLimitReached)?;
        left.store(after, Relaxed);
        Ok(())
    }
}

/// The first bytes of a gzip, by which usvg tells an SVGZ.
const GZIP: [u8; 2] = [0x1f, 0x8b];

/// The SVG or SVGZ `bytes` read by usvg as `Tree::from_data` reads them, but refused when nested
/// beyond `SVG_MAX_DEPTH`, with the error usvg gives for groups too deep, with more than
/// `SVG_MAX_NODES` or entities that make more text than `Left` allows, with the error usvg gives for
/// too many nodes, or when its text unzips beyond what `SVG_UNZIPPED_PER_BYTE` allows, with the error
/// usvg gives for a gzip it cannot read. An SVG embedded
/// in it (an image, by a data address) is read while the file around it is: their levels count
/// together, and one that would go beyond is left out, as usvg leaves out one it cannot read; so
/// is one with too many nodes or too much text from its entities, and a gzipped one whose text would go beyond what the file has left
/// to unzip. Pictures named
/// by a path are left out, as `own_pictures` does, whatever `options` says; the pictures inside
/// are read by `options`'s resolver (a drawing's, kept once: `cad_svg::options`).
pub(super) fn svg_tree(bytes: &[u8], mut options: usvg::Options<'static>) -> std::result::Result<usvg::Tree, usvg::Error> {
    let left = Left::of(bytes.len());
    let text = svg_text(bytes, &left.unzipped)?;
    let (doc, work) = svg_document(&text, &left)?;
    let _levels = SvgLevels::take(work).ok_or(usvg::roxmltree::Error::NodesLimitReached)?;
    let data = std::mem::take(&mut options.image_href_resolver).resolve_data;
    let resolve_string = own_pictures().resolve_string;
    // `None`: no text, left to usvg (a PNG…). An empty `Some`: an SVG too deep here, or a text no
    // SVG usvg reads (too many nodes: usvg would parse them all again).
    let levels = |bytes: &[u8], left: &Left| std::str::from_utf8(bytes).ok().map(|t| svg_document(t, left).ok().and_then(|(_, work)| SvgLevels::take(work)));
    let resolver = usvg::ImageHrefResolver {
        resolve_data: Box::new(move |mime, bytes, o| {
            // A gzip usvg would read as an SVGZ (its only two kinds for it) is unzipped here, within
            // what is left, and usvg given the SVG's text: usvg would unzip it again with no
            // limit. One still a gzip inside is no SVG usvg reads. Of other kinds usvg unzips none.
            let (mime, bytes) = match bytes.starts_with(&GZIP) && matches!(mime, "image/svg+xml" | "text/plain") {
                true => ("image/svg+xml", std::sync::Arc::new(unzip(&bytes, &left.unzipped).ok().filter(|t| !t.starts_with(&GZIP))?)),
                false => (mime, bytes),
            };
            match levels(&bytes, &left) {
                Some(None) => None,
                _levels => data(mime, bytes, o),
            }
        }),
        resolve_string,
    };
    // usvg's own limit too, for the one thing `svg_work` counts as fewer levels than usvg goes down: a ring of `<use>`,
    // which it follows until this limit, 1024 unless told. Twice ours: to usvg a `<use>` is two levels.
    usvg::Tree::from_xmltree(&doc, &usvg::Options { image_href_resolver: resolver, max_depth: 2 * SVG_MAX_DEPTH as u32, ..options })
}

/// usvg's resolver of the pictures an SVG names (`<image>`, `<feImage>`): only those inside it, by
/// a data address. One named by a path is left out and its file never opened, as browsers do for
/// SVG pictures (usvg's own resolver opens the files). The SVGs the program makes itself (CAD,
/// editor) carry their pictures as data addresses.
pub(crate) fn own_pictures() -> usvg::ImageHrefResolver<'static> {
    usvg::ImageHrefResolver { resolve_data: usvg::ImageHrefResolver::default_data_resolver(), resolve_string: Box::new(|_, _| None) }
}

thread_local! {
    /// The levels of the SVGs being read on this thread: a file, the SVG embedded in it, the one
    /// embedded in that… usvg reads each inside the reading of the one around it. And how many
    /// times one embedded in the last of them is held at most: copied with the pattern it is in.
    static SVG_LEVELS: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 1)) };
}

/// The levels and the copies of an SVG taken on this thread's `SVG_LEVELS` while it lives, if all
/// the levels stay within `SVG_MAX_DEPTH`: what was there before.
struct SvgLevels((usize, usize));

impl SvgLevels {
    fn take(work: Work) -> Option<Self> {
        let before = SVG_LEVELS.get();
        let all = before.0 + work.levels as usize;
        (all <= SVG_MAX_DEPTH).then(|| {
            SVG_LEVELS.set((all, before.1.saturating_mul(work.copies as usize + 1)));
            Self(before)
        })
    }
}

impl Drop for SvgLevels {
    fn drop(&mut self) {
        SVG_LEVELS.set(self.0);
    }
}

/// The text of an SVG, unzipped if it is an SVGZ, within what is `left` to unzip.
fn svg_text<'a>(bytes: &'a [u8], left: &AtomicUsize) -> std::result::Result<std::borrow::Cow<'a, str>, usvg::Error> {
    if bytes.starts_with(&GZIP) {
        return String::from_utf8(unzip(bytes, left)?).map(Into::into).map_err(|_| usvg::Error::NotAnUtf8Str);
    }
    std::str::from_utf8(bytes).map(Into::into).map_err(|_| usvg::Error::NotAnUtf8Str)
}

/// The gzip `bytes` unzipped as usvg unzips an SVGZ (its first member), if they fit in what is
/// `left` of what the file may unzip, then taken from it; past it, never read further, the
/// error usvg gives for a gzip it cannot read. Measured first, unzipped to nowhere, and only
/// then kept, in a text of its size: one too large holds no memory, and none grows by doubling.
fn unzip(bytes: &[u8], left: &AtomicUsize) -> std::result::Result<Vec<u8>, usvg::Error> {
    use std::io::Read;
    let gzip = || flate2::read::GzDecoder::new(bytes);
    // One file is read on one thread: nothing else takes from `left` in between.
    let most = left.load(Relaxed);
    let size = std::io::copy(&mut gzip().take(most as u64 + 1), &mut std::io::sink()).map_err(|_| usvg::Error::MalformedGZip)?;
    let size = usize::try_from(size).ok().filter(|&n| n <= most).ok_or(usvg::Error::MalformedGZip)?;
    let mut text = Vec::with_capacity(size);
    gzip().take(size as u64).read_to_end(&mut text).map_err(|_| usvg::Error::MalformedGZip)?;
    left.fetch_sub(size, Relaxed);
    Ok(text)
}

/// `text` parsed as usvg parses it, if the text its entities make, and what usvg would make and go
/// through (`svg_work`), fit in what is `left` of each, then taken from it, with that work. A `<use>`
/// holds a copy of what it names, as usvg reads it: a chain of 200 of them, flat in the file,
/// overflowed the stack. An SVG inside another is read again for each use of its picture, and copied
/// with a pattern it is in: the bytes of the file pay for none of those, so its elements count too.
fn svg_document<'a>(text: &'a str, left: &Left) -> std::result::Result<(usvg::roxmltree::Document<'a>, Work), usvg::Error> {
    Left::take(&left.entities, entities_made(text))?;
    let doc = usvg::roxmltree::Document::parse_with_options(text, usvg::roxmltree::ParsingOptions { allow_dtd: true, nodes_limit: SVG_MAX_NODES, ..Default::default() })?;
    let work = svg_work(&doc).ok_or(usvg::roxmltree::Error::NodesLimitReached)?;
    let (around, copies) = SVG_LEVELS.get();
    let made = work.bytes.saturating_add(if around > 0 { work.once } else { 0 });
    Left::take(&left.passes, (work.passes as usize).saturating_mul(copies))?;
    Left::take(&left.made, usize::try_from(made).unwrap_or(usize::MAX).saturating_mul(copies))?;
    Ok((doc, work))
}

/// The blanks of XML, and of the addresses in an SVG.
pub(super) const BLANKS: [char; 4] = [' ', '\t', '\n', '\r'];

/// How much text the references of the XML `text` to the entities of its doctype make, counted
/// without reading it and never less than roxmltree makes: every `<!ENTITY` counts, in a comment too,
/// and every reference.
fn entities_made(text: &str) -> usize {
    let mut declared = std::collections::HashMap::<&str, Vec<&str>>::new();
    for after in text.split("<!ENTITY").skip(1) {
        // Of `text`, not only up to the next `<!ENTITY`, which may be inside the value.
        let after = &text[after.as_ptr() as usize - text.as_ptr() as usize..];
        let Some((name, value)) = after.strip_prefix(BLANKS).and_then(|d| d.trim_start_matches(BLANKS).split_once(BLANKS)) else { continue };
        let value = value.trim_start_matches(BLANKS);
        let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) else { continue };
        declared.entry(name).or_default().extend(value[1..].split_once(quote).map(|(v, _)| v));
    }
    if declared.is_empty() {
        return 0;
    }
    let names = |t: &str, made: &dyn Fn(&str) -> usize| t.split('&').skip(1).filter_map(|r| r.split_once(';')).fold(0usize, |n, (name, _)| n.saturating_add(made(name)));
    // An entity may name others, 10 one inside the other: roxmltree refuses more.
    let mut made = std::collections::HashMap::<&str, usize>::new();
    for _ in 0..10 {
        let inside = |name: &str| made.get(name).copied().unwrap_or(0);
        made = declared.iter().map(|(name, values)| (*name, values.iter().fold(0usize, |n, v| n.saturating_add(v.len()).saturating_add(names(v, &inside))).max(ENTITY_LEAST))).collect();
    }
    names(text, &|name| made.get(name).copied().unwrap_or(0))
}

/// What the text of the SVG or SVGZ `bytes` holds, as `svg_tree` reads it (audit 15/12, S15.6):
/// its length, unzipped if it is an SVGZ, and how many elements it opens (each `<` that closes
/// none: comments counted too). From `bytes`, the start of a file of `file` bytes, both go by the
/// same share of the whole. An SVGZ that unzips beyond what `svg_tree` allows it is refused
/// before it holds anything: (0, 0).
pub(crate) fn svg_size(bytes: &[u8], file: u64) -> (u64, u64) {
    let mut text = Counted::default();
    if bytes.starts_with(&GZIP) {
        let most = usize::try_from(file).unwrap_or(usize::MAX).saturating_mul(SVG_UNZIPPED_PER_BYTE).max(SVG_UNZIPPED_FLOOR) as u64;
        // Only the start of a gzip, or a broken one: what came out of it.
        let _ = std::io::copy(&mut std::io::Read::take(flate2::read::GzDecoder::new(bytes), most + 1), &mut text);
        if text.len > most {
            return (0, 0);
        }
    } else {
        std::io::Write::write_all(&mut text, bytes).ok();
    }
    let whole = |n: u64| match bytes.len() as u64 {
        0 => n,
        read if read < file => (n as u128 * u128::from(file) / u128::from(read)).min(u128::from(u64::MAX)) as u64,
        _ => n,
    };
    (whole(text.len), whole(text.opened))
}

/// The bytes of a text written to it, counted: all of them, and the `<` that close no element.
#[derive(Default)]
struct Counted {
    len: u64,
    opened: u64,
    /// The last byte written was a `<`.
    after_lt: bool,
}

impl std::io::Write for Counted {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for &b in buf {
            self.opened += u64::from(self.after_lt && b != b'/');
            self.after_lt = b == b'<';
        }
        self.len += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::SVG_UNZIPPED_FLOOR;
    use crate::decode::{decode, header, thumbnail, usvg_options};
    use resvg::usvg;

    /// A red PNG of 4 × 4 pixels.
    fn red_png() -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    /// An SVG of 10 × 10 covered by the picture at `href`, named in both ways SVG has.
    fn svg_of(href: &str) -> Vec<u8> {
        let image = |attr: &str| format!(r#"<image width="10" height="10" preserveAspectRatio="none" {attr}="{href}"/>"#);
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10">{}{}</svg>"#, image("href"), image("xlink:href")).into_bytes()
    }

    /// Whether the picture of `svg` is drawn by each way the program reads an SVG: the viewer, the
    /// grid, the options with the fonts (CAD, editor) and the icons.
    fn shown(svg: &[u8]) -> [bool; 4] {
        let red = |[r, g, _, a]: [u8; 4]| r > 200 && g < 50 && a > 200;
        let middle = |c: &eframe::egui::ColorImage| red(c.pixels()[c.resolution()[1] / 2 * c.resolution()[0] + c.resolution()[0] / 2].to_array());
        let grid = thumbnail(svg, "a.svg", 64).unwrap().to_rgba8();
        let fonts = usvg::Tree::from_data(svg, &usvg_options()).unwrap();
        [middle(&decode(svg, "a.svg").unwrap()), red(grid.get_pixel(grid.width() / 2, grid.height() / 2).0), fonts.root().has_children(), middle(&crate::icons::render(std::str::from_utf8(svg).unwrap(), 16))]
    }

    /// A folder of this test's own, empty.
    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-svg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A picture an SVG names by a path of this computer is not drawn, in any of the ways the
    /// program reads SVGs.
    #[test]
    fn svg_draws_no_picture_from_a_file() {
        let dir = dir("file");
        let png = dir.join("red.png");
        std::fs::write(&png, red_png()).unwrap();
        let drawn = shown(&svg_of(&png.to_string_lossy()));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(drawn, [false; 4], "a picture read from a file");
    }

    /// The pictures inside an SVG, by a data address, are still drawn.
    #[test]
    fn svg_draws_its_own_pictures() {
        use base64::Engine;
        let data = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(red_png()));
        assert_eq!(shown(&svg_of(&data)), [true; 4]);
    }

    /// A file named by an SVG is not even opened. The file is a pipe nobody writes to: opening it
    /// waits for a writer, and past the usual limit the test becomes one, so that the reading ends
    /// and the test fails.
    #[cfg(unix)]
    #[test]
    fn svg_opens_no_file_it_names() {
        use std::os::unix::{ffi::OsStrExt, fs::OpenOptionsExt};
        use std::sync::mpsc::RecvTimeoutError;
        use std::time::Duration;
        let dir = dir("pipe");
        let pipe = dir.join("never.png");
        let c_path = std::ffi::CString::new(pipe.as_os_str().as_bytes()).unwrap();
        // SAFETY: `c_path` is a valid NUL-terminated path that outlives the call.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0, "the pipe");
        let svg = svg_of(&pipe.to_string_lossy());
        // The system fonts, loaded before the clock starts.
        drop(usvg_options());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let read = [crate::decode::header(&svg, "a.svg").is_some(), decode(&svg, "a.svg").is_ok(), thumbnail(&svg, "a.svg", 64).is_ok(), usvg::Tree::from_data(&svg, &usvg_options()).is_ok(), usvg::Tree::from_data(&svg, &crate::decode::usvg_plain()).is_ok()];
            let _ = tx.send(read);
        });
        let (wait, mut opened) = (crate::test_wait::Wait::new(), 0);
        let read = loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(read) => break read,
                Err(RecvTimeoutError::Disconnected) => panic!("the reading panicked"),
                // A reader is waiting on the pipe: opened for writing and closed, it gives it an empty file.
                Err(_) if wait.over() => opened += usize::from(std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(&pipe).is_ok()),
                Err(_) => {}
            }
        };
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((read, opened), ([true; 5], 0), "(read, times the file was opened)");
    }

    /// A made-up SVG of 10 × 10 all red, gzipped, with `spaces` spaces in a comment after the
    /// square: as much text as wanted from a small file (test data, nothing real). Written to the
    /// gzip in pieces: no text that large is held here.
    fn padded_svgz(spaces: usize) -> Vec<u8> {
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="red"/><!--"#).unwrap();
        let piece = vec![b' '; 1 << 20];
        let mut more = spaces;
        while more > 0 {
            let n = more.min(piece.len());
            gz.write_all(&piece[..n]).unwrap();
            more -= n;
        }
        gz.write_all(b"--></svg>").unwrap();
        gz.finish().unwrap()
    }

    /// A data address of `bytes` declared as `mime`.
    fn data_of(mime: &str, bytes: &[u8]) -> String {
        use base64::Engine;
        format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
    }

    /// Audit 15/12, S.2: an SVGZ whose text is 16 times `SVG_UNZIPPED_FLOOR`, from a file of about
    /// 260 KB, is refused by the metadata (`header`), the viewer (`decode`) and the grid
    /// (`thumbnail`) with the error of a broken SVGZ, never unzipped whole; the same gzip inside an
    /// SVG, as a picture by a data address, whatever it is declared as, is left out and the SVG
    /// around it read. Before, each unzipped the whole of it, the picture inside twice. The memory
    /// held is that of the same file with a small SVGZ, and 8 bytes for each byte of the file (as
    /// `thumb_memory` counts for an SVG: the data addresses, their bytes): the text too large is
    /// never kept.
    #[test]
    fn s2_svgz_unzips_within_a_limit() {
        let bomb = padded_svgz(16 * SVG_UNZIPPED_FLOOR);
        let broken = &padded_svgz(100)[..60];
        // The system fonts, loaded before memory is counted.
        drop(usvg_options());
        let peaks = |bytes: &[u8], name: &str| {
            let (h, most_h) = crate::test_alloc::peak(|| header(bytes, name).is_some());
            let (d, most_d) = crate::test_alloc::peak(|| decode(bytes, name).map(|_| ()));
            let (t, most_t) = crate::test_alloc::peak(|| thumbnail(bytes, name, 64).is_ok());
            ((h, d, t), [most_h, most_d, most_t])
        };
        // `file` made with the bomb, compared with the same made with a small SVGZ.
        let read = |file: &dyn Fn(&[u8]) -> Vec<u8>, name: &str| {
            let (_, small) = peaks(&file(&padded_svgz(0)), name);
            let bytes = file(&bomb);
            let (read, most) = peaks(&bytes, name);
            for (most, small) in most.into_iter().zip(small) {
                assert!(most < small + 8 * bytes.len() + (1 << 20), "{name}: {most} bytes held to read it, {small} with a small SVGZ");
            }
            read
        };
        let (h, d, t) = read(&|z| z.to_vec(), "x.svgz");
        assert_eq!((h, t), (false, false), "an SVGZ unzipping beyond the limit read");
        assert_eq!(d.unwrap_err(), decode(broken, "x.svgz").unwrap_err(), "not the error of a broken SVGZ");
        for mime in ["image/svg+xml", "text/plain", "image/png"] {
            let (h, d, t) = read(&|z| svg_of(&data_of(mime, z)), "x.svg");
            assert_eq!((h, d, t), (true, Ok(()), true), "{mime}: the SVG around it");
        }
    }

    /// A made-up SVG of 10 × 10 all red whose doctype declares the entity `e`, `value`, named
    /// `times` times in a row in an attribute (`attribute`) or in a text (test data, nothing real).
    fn entity_svg(value: &str, times: usize, attribute: bool) -> Vec<u8> {
        let named = "&e;".repeat(times);
        let (id, text) = if attribute { (named.as_str(), "") } else { ("a", named.as_str()) };
        format!(r#"<!DOCTYPE svg [<!ENTITY x "1234567890"><!ENTITY e "{value}">]><svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect id="{id}" width="10" height="10" fill="red"/><desc>{text}</desc></svg>"#).into_bytes()
    }

    fn gzipped(bytes: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(bytes).unwrap();
        gz.finish().unwrap()
    }

    /// Audit 0.80.0, N25.1: the text the entities of a doctype make is counted before the XML is
    /// read. An entity of 64 KB named 1024 times, in an attribute or in a text, made 64 MB from a
    /// file of 70 KB (and as many GB as wanted from a larger one); one of 1 KB that names a
    /// small one 255 times, named 8000 times, 20 MB in 2 million pieces. Refused holding about the
    /// file's text, by the metadata, the viewer and the grid, also gzipped; inside an SVG, by a data
    /// address, left out.
    #[test]
    fn n25_1_entities_counted_before_the_xml_is_read() {
        drop(usvg_options());
        let long = " ".repeat(64 << 10);
        let nested = "&x;".repeat(255);
        for (what, svg) in [("attribute", entity_svg(&long, 1024, true)), ("text", entity_svg(&long, 1024, false)), ("nested", entity_svg(&nested, 8000, true)), ("nested in a text", entity_svg(&nested, 8000, false))] {
            for (name, file) in [("x.svg", svg.clone()), ("x.svgz", gzipped(&svg))] {
                let (read, most) = crate::test_alloc::peak(|| header(&file, name).is_some());
                assert!(!read, "{what}, {name}: read, {} MiB held", most >> 20);
                assert!(most < 2 * svg.len() + (1 << 20), "{what}, {name}: {} MiB held for a text of {} KiB", most >> 20, svg.len() >> 10);
                assert!(decode(&file, name).is_err() && thumbnail(&file, name, 64).is_err(), "{what}, {name}: drawn");
            }
            let outer = svg_of(&data_of("image/svg+xml", &svg));
            let (read, most) = crate::test_alloc::peak(|| header(&outer, "x.svg").is_some());
            assert!(read && most < 8 * outer.len() + (1 << 20), "{what}, inside: read {read}, {} MiB held", most >> 20);
        }
    }

    /// Audit 0.80.0, N25.1: SVGs with the entities Illustrator writes (addresses of namespaces,
    /// styles named by every path: made up here) are drawn as before, a large one too: 100,000
    /// paths, a text of 4 MB that makes 11 MB more.
    #[test]
    fn n25_1_entities_of_illustrator_still_drawn() {
        let svg = |paths: usize| {
            let path = r#"<path style="&st0;" d="M0 0H10V10H0z"/>"#.repeat(paths);
            format!(r#"<?xml version="1.0"?><!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [<!ENTITY ns_svg "http://www.w3.org/2000/svg"><!ENTITY st0 "fill:#FF0000;stroke:none;stroke-width:0.25;stroke-linecap:round;stroke-linejoin:round;stroke-miterlimit:10;">]><svg xmlns="&ns_svg;" width="10" height="10">{path}</svg>"#)
        };
        for paths in [1, 100_000] {
            let text = svg(paths);
            for bytes in [text.clone().into_bytes(), gzipped(text.as_bytes())] {
                let tree = super::svg_tree(&bytes, crate::decode::usvg_plain()).unwrap_or_else(|e| panic!("{paths} paths: {e}"));
                assert_eq!(tree.root().children().len(), paths);
            }
        }
        let shown = decode(svg(1).as_bytes(), "x.svg").unwrap();
        let [r, g, b, a] = shown.pixels()[shown.pixels().len() / 2 + 100].to_array();
        assert_eq!([r, g, b, a], [255, 0, 0, 255]);
    }

    /// Audit 15/12, S.2: an SVGZ within the limit is still drawn, as a file and inside an SVG; a
    /// gzipped PNG inside an SVG is still not drawn, as usvg reads none (only the SVGs inside are
    /// unzipped, never given to usvg as something else).
    #[test]
    fn s2_svgz_within_the_limit_still_drawn() {
        use std::io::Write;
        let svgz = padded_svgz(1000);
        let middle = |c: &eframe::egui::ColorImage| {
            let [r, g, _, a] = c.pixels()[c.resolution()[1] / 2 * c.resolution()[0] + c.resolution()[0] / 2].to_array();
            r > 200 && g < 50 && a > 200
        };
        assert!(middle(&decode(&svgz, "x.svgz").unwrap()), "the SVGZ");
        for mime in ["image/svg+xml", "text/plain"] {
            assert!(middle(&decode(&svg_of(&data_of(mime, &svgz)), "x.svg").unwrap()), "{mime}: the SVGZ inside");
        }
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&red_png()).unwrap();
        let png_gz = gz.finish().unwrap();
        for mime in ["image/png", "text/plain", "image/svg+xml"] {
            assert!(!middle(&decode(&svg_of(&data_of(mime, &png_gz)), "x.svg").unwrap()), "{mime}: a gzipped PNG drawn");
        }
    }

    /// Audit 15/12, S.2: the gzipped SVGs inside an SVG unzip within one limit all together, not
    /// each: three in a row, each a third of `SVG_UNZIPPED_FLOOR`, in a small SVG, are drawn while
    /// their text fits, the third left out. Each covers a third of the width, red.
    #[test]
    fn s2_svgz_inside_unzip_within_one_limit() {
        let third = data_of("image/svg+xml", &padded_svgz(SVG_UNZIPPED_FLOOR / 3));
        let images: String = (0..3).map(|i| format!(r#"<image x="{}" width="10" height="30" preserveAspectRatio="none" href="{third}"/>"#, i * 10)).collect();
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="30">{images}</svg>"#);
        let shown = decode(svg.as_bytes(), "x.svg").unwrap();
        let red = |i: usize| {
            let [r, g, _, a] = shown.pixels()[shown.resolution()[1] / 2 * shown.resolution()[0] + shown.resolution()[0] * (2 * i + 1) / 6].to_array();
            r > 200 && g < 50 && a > 200
        };
        assert_eq!([red(0), red(1), red(2)], [true, true, false]);
    }

    /// A made-up SVG of 10 × 10 holding `n` empty groups, as dense as an SVG can be: an element
    /// every 4 bytes (test data, nothing real).
    fn dense_svg(n: usize) -> String {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{}</svg>"#, "<g/>".repeat(n))
    }

    /// Audit 15/12, S15.6: the memory the thumbnail of a dense SVG holds stays within what
    /// `thumb_memory` reserves for it, from an SVG and from the same gzipped (an SVGZ of 19 KB).
    /// Before, 8 bytes for each byte of the file: 990,000 groups held 365 MiB with 129 reserved,
    /// and their SVGZ 369 with 96.
    #[test]
    fn s15_6_dense_svg_held_within_its_reservation() {
        use std::io::Write;
        let text = dense_svg(990_000);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(text.as_bytes()).unwrap();
        let svgz = gz.finish().unwrap();
        drop(usvg_options());
        for (name, bytes) in [("x.svg", text.as_bytes()), ("x.svgz", &svgz[..])] {
            let (drawn, most) = crate::test_alloc::peak(|| thumbnail(bytes, name, 256).is_ok());
            let reserved = crate::thumb_memory::estimate(bytes, name);
            assert!(drawn && most as u64 <= reserved, "{name}: drawn {drawn}, {} MiB held, {} MiB reserved", most >> 20, reserved >> 20);
        }
    }

    /// Audit 15/12, S15.6, a known limit (Piero, 15/12): the copies `<use>` makes are not in what
    /// `thumb_memory` reserves, since they show only once the XML is read. A made-up SVG of about
    /// 20 KB, 990 `<use>` of one group of 1000 empty groups, held 282 MiB for its thumbnail, with
    /// 96 reserved (build with the checks of the tests). This test checks that it is still so:
    /// once the reservation counts those copies, it fails, and is to be turned around.
    #[test]
    fn s15_6_use_copies_not_reserved_known_limit() {
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><defs><g id="a">{}</g></defs>{}</svg>"##,
            "<g/>".repeat(1000),
            r##"<use href="#a"/>"##.repeat(990)
        );
        drop(usvg_options());
        let (drawn, most) = crate::test_alloc::peak(|| thumbnail(svg.as_bytes(), "x.svg", 256).is_ok());
        let reserved = crate::thumb_memory::estimate(svg.as_bytes(), "x.svg");
        println!("{} bytes: {} MiB held, {} MiB reserved", svg.len(), most >> 20, reserved >> 20);
        assert!(drawn && most as u64 > 2 * reserved, "{} MiB held, {} MiB reserved: the limit is gone", most >> 20, reserved >> 20);
    }

    /// Audit 15/12, S15.6: `svg_size` counts the text of an SVG and the elements it opens (closing
    /// tags not), from the start of a file as the same share of the whole; of an SVGZ its text
    /// unzipped, and nothing for one that unzips beyond what `svg_tree` allows (refused before it
    /// holds anything).
    #[test]
    fn s15_6_size_of_an_svg_text() {
        use std::io::Write;
        let text = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><g><rect width="1" height="1"/></g><!-- a made-up comment --></svg>"#;
        let len = text.len() as u64;
        assert_eq!(super::svg_size(text.as_bytes(), len), (len, 4));
        let dense = dense_svg(1000);
        let all = dense.len() as u64;
        let (half_text, half_opened) = super::svg_size(&dense.as_bytes()[..dense.len() / 2], all);
        assert!(half_text == all && (980..=1020).contains(&half_opened), "half of the file read: {half_text} bytes, {half_opened} elements, of {all} and 1001");
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(text.as_bytes()).unwrap();
        let svgz = gz.finish().unwrap();
        assert_eq!(super::svg_size(&svgz, svgz.len() as u64), (len, 4));
        let bomb = padded_svgz(16 * SVG_UNZIPPED_FLOOR);
        assert_eq!(super::svg_size(&bomb, bomb.len() as u64), (0, 0));
    }

    /// Audit 0.80.0, E.17, E.20: files that make usvg hold more than the limit (lowered here to 1 MB, so
    /// that they are small: made up) are refused by the metadata, the viewer and the grid, also
    /// gzipped, before usvg reads them; inside another SVG, by a data address, left out.
    #[test]
    fn e20_what_usvg_makes_is_counted_before() {
        drop(usvg_options());
        let long = " x".repeat(8 << 10);
        let zigzag = "M0 0".to_owned() + &"L1 1L2 0".repeat(10);
        let markers: String = (0..3).map(|k| format!(r##"<marker id="r{k}"><path d="{zigzag}" marker-mid="url(#r{})" stroke="red"/></marker>"##, k + 1)).collect();
        let svg = |body: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{body}</svg>"#).into_bytes();
        let files = [
            ("style sheet", svg(&format!("<style>*{{font-family:{long}}}</style>{}", "<g/>".repeat(500)))),
            ("markers", svg(&format!(r##"{markers}<path d="{zigzag}" marker-mid="url(#r0)" stroke="red"/>"##))),
        ];
        super::MADE_FLOOR.set(1 << 20);
        for (what, file) in &files {
            for (name, file) in [("x.svg", file.clone()), ("x.svgz", gzipped(file))] {
                let (read, most) = crate::test_alloc::peak(|| header(&file, name).is_some());
                assert!(!read && most < 3 << 20, "{what}, {name}: read {read}, {most} bytes held");
                assert!(decode(&file, name).is_err() && thumbnail(&file, name, 64).is_err(), "{what}, {name}: drawn");
            }
            let outer = svg_of(&data_of("image/svg+xml", file));
            let (read, most) = crate::test_alloc::peak(|| header(&outer, "x.svg").is_some());
            assert!(read && most < 4 << 20, "{what}, inside: read {read}, {most} bytes held");
        }
        // An SVG inside, read again for each `<use>` of its picture: 500 outlines, 30 times (4.6 MB held).
        let inside = data_of("image/svg+xml", &svg(&r#"<path d="M0 0h1v1"/>"#.repeat(500)));
        let outer = svg(&(format!(r#"<image id="i" width="10" height="10" href="{inside}"/>"#) + &r##"<use href="#i"/>"##.repeat(30)));
        let (read, most) = crate::test_alloc::peak(|| header(&outer, "x.svg").is_some());
        assert!(read && most < 3 << 20, "inside and used: read {read}, {most} bytes held");
    }

    /// Audit 0.80.0, E.20: an SVG inside a pattern (made up here) is read once, but copied with the
    /// pattern for each shape: left out when all the copies are beyond the limit, lowered to 1 MB.
    #[test]
    fn e20_an_svg_in_a_pattern_counts_for_each_copy() {
        drop(usvg_options());
        let svg = |body: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{body}</svg>"#).into_bytes();
        let inside = data_of("image/svg+xml", &svg(&r#"<path d="M0 0h1v1"/>"#.repeat(500)));
        let file = |shapes: usize| svg(&(format!(r#"<pattern id="p" width="1" height="1"><image width="1" height="1" href="{inside}"/></pattern>"#) + &r##"<rect width="1" height="1" fill="url(#p)"/>"##.repeat(shapes)));
        super::MADE_FLOOR.set(1 << 20);
        let (read, few) = crate::test_alloc::peak(|| header(&file(2), "x.svg").is_some());
        assert!(read && few > 200 << 10, "of two shapes: read {read}, {few} bytes held, left out");
        let outer = file(100);
        let (read, most) = crate::test_alloc::peak(|| header(&outer, "x.svg").is_some());
        assert!(read && most < 3 << 20, "of 100 shapes: read {read}, {most} bytes held");
    }
}
