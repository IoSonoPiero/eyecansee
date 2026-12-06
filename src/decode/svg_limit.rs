//! The depth of SVGs, read by usvg with recursions on threads of 2 MiB (audit 27/11, DS2): an SVG
//! nested too deep is refused before usvg reads it, an SVG embedded in it too deep left out.

use resvg::usvg;

/// The deepest nesting of elements an SVG may have, its root counted (audit 27/11, DS2). usvg
/// reads the elements by recursion on the program's threads, which have 2 MiB of stack: groups
/// up to 1024 levels, the spans of a text with no limit. In a build with the checks of the tests,
/// 700 nested groups or 400 spans overflowed it. An overflowed stack aborts
/// the whole program. 10,095 SVGs of a Fedora system nest at most 16 levels deep.
pub(super) const SVG_MAX_DEPTH: usize = 128;

/// The SVG or SVGZ `bytes` read by usvg as `Tree::from_data` reads them, but refused when nested
/// beyond `SVG_MAX_DEPTH`, with the error usvg gives for groups too deep. An SVG embedded in it (an
/// image, by a data address) is read while the file around it is: their levels count together,
/// and one that would go beyond is left out, as usvg leaves out one it cannot read. Pictures named
/// by a path are left out, as `own_pictures` does, whatever `options` says; the pictures inside
/// are read by `options`'s resolver (a drawing's, kept once: `cad_svg::options`).
pub(super) fn svg_tree(bytes: &[u8], mut options: usvg::Options<'static>) -> std::result::Result<usvg::Tree, usvg::Error> {
    let text = svg_text(bytes)?;
    let (doc, depth) = svg_document(&text)?;
    let _levels = SvgLevels::take(depth).ok_or(usvg::roxmltree::Error::NodesLimitReached)?;
    let data = std::mem::take(&mut options.image_href_resolver).resolve_data;
    let resolve_string = own_pictures().resolve_string;
    // `None`: not an SVG, left to usvg. An empty `Some`: an SVG too deep here.
    let levels = |bytes: &[u8]| svg_text(bytes).ok().and_then(|t| svg_document(&t).ok().map(|(_, depth)| SvgLevels::take(depth)));
    let resolver = usvg::ImageHrefResolver {
        resolve_data: Box::new(move |mime, bytes, o| match levels(&bytes) {
            Some(None) => None,
            _levels => data(mime, bytes, o),
        }),
        resolve_string,
    };
    usvg::Tree::from_xmltree(&doc, &usvg::Options { image_href_resolver: resolver, ..options })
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
    /// embedded in that… usvg reads each inside the reading of the one around it.
    static SVG_LEVELS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `depth` levels taken on this thread's `SVG_LEVELS` while it lives, if all of them stay within
/// `SVG_MAX_DEPTH`.
struct SvgLevels(usize);

impl SvgLevels {
    fn take(depth: usize) -> Option<Self> {
        let all = SVG_LEVELS.get() + depth;
        (all <= SVG_MAX_DEPTH).then(|| {
            SVG_LEVELS.set(all);
            Self(depth)
        })
    }
}

impl Drop for SvgLevels {
    fn drop(&mut self) {
        SVG_LEVELS.set(SVG_LEVELS.get() - self.0);
    }
}

/// The text of an SVG, unzipped if it is an SVGZ.
fn svg_text(bytes: &[u8]) -> std::result::Result<std::borrow::Cow<'_, str>, usvg::Error> {
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let unzipped = usvg::decompress_svgz(bytes)?;
        return String::from_utf8(unzipped).map(Into::into).map_err(|_| usvg::Error::NotAnUtf8Str);
    }
    std::str::from_utf8(bytes).map(Into::into).map_err(|_| usvg::Error::NotAnUtf8Str)
}

/// `text` parsed as usvg parses it, with how deep its elements nest. A `<use>` holds a copy of
/// what it names, as usvg reads it: a chain of 200 of them, flat in the file, overflowed the stack.
fn svg_document(text: &str) -> std::result::Result<(usvg::roxmltree::Document<'_>, usize), usvg::Error> {
    let doc = usvg::roxmltree::Document::parse_with_options(text, usvg::roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() })?;
    let depth = svg_depth(&doc);
    Ok((doc, depth))
}

/// The levels of `doc`'s elements, `<use>` through what it names, counted without a recursion
/// (the parser has none either). A `<use>` that names its own ancestor counts nothing more: usvg
/// leaves those out.
fn svg_depth(doc: &usvg::roxmltree::Document) -> usize {
    use usvg::roxmltree::Node;
    let named: std::collections::HashMap<&str, Node> = doc.descendants().filter_map(|n| Some((n.attribute("id")?, n))).collect();
    let target = |n: Node| {
        let href = n.attribute(("http://www.w3.org/1999/xlink", "href")).or_else(|| n.attribute("href"))?;
        (n.has_tag_name("use")).then(|| named.get(href.strip_prefix('#')?).copied()).flatten()
    };
    let size = doc.descendants().map(|n| n.id().get_usize() + 1).max().unwrap_or(0);
    // Each element's levels, itself and below it; `opened` while those below are counted.
    let (mut levels, mut opened) = (vec![None; size], vec![false; size]);
    let mut stack = vec![(doc.root_element(), false)];
    while let Some((n, counted_below)) = stack.pop() {
        let i = n.id().get_usize();
        let below = n.children().filter(Node::is_element).chain(target(n));
        if counted_below {
            levels[i] = Some(1 + below.filter_map(|c| levels[c.id().get_usize()]).max().unwrap_or(0));
        } else if levels[i].is_none() && !opened[i] {
            opened[i] = true;
            stack.push((n, true));
            stack.extend(below.map(|c| (c, false)));
        }
    }
    levels[doc.root_element().id().get_usize()].unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use crate::decode::{decode, thumbnail, usvg_options};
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
        let middle = |c: &eframe::egui::ColorImage| red(c.pixels[c.size[1] / 2 * c.size[0] + c.size[0] / 2].to_array());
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
    /// waits for a writer, and after 10 seconds the test becomes one, so that the reading ends and
    /// the test fails.
    #[cfg(unix)]
    #[test]
    fn svg_opens_no_file_it_names() {
        use std::os::unix::{ffi::OsStrExt, fs::OpenOptionsExt};
        use std::time::{Duration, Instant};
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
        let (started, mut opened) = (Instant::now(), 0);
        let read = loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(read) => break read,
                // A reader is waiting on the pipe: opened for writing and closed, it gives it an empty file.
                Err(_) if started.elapsed() > Duration::from_secs(10) => opened += usize::from(std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(&pipe).is_ok()),
                Err(_) => {}
            }
        };
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((read, opened), ([true; 5], 0), "(read, times the file was opened)");
    }
}
