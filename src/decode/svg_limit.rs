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
/// image, by a data address or a file) is read while the file around it is: their levels count
/// together, and one that would go beyond is left out, as usvg leaves out one it cannot read.
pub(super) fn svg_tree(bytes: &[u8], options: usvg::Options<'static>) -> std::result::Result<usvg::Tree, usvg::Error> {
    let text = svg_text(bytes)?;
    let (doc, depth) = svg_document(&text)?;
    let _levels = SvgLevels::take(depth).ok_or(usvg::roxmltree::Error::NodesLimitReached)?;
    let images = usvg::ImageHrefResolver::default();
    let (data, string) = (images.resolve_data, images.resolve_string);
    // `None`: not an SVG, left to usvg. An empty `Some`: an SVG too deep here.
    let levels = |bytes: &[u8]| svg_text(bytes).ok().and_then(|t| svg_document(&t).ok().map(|(_, depth)| SvgLevels::take(depth)));
    let resolver = usvg::ImageHrefResolver {
        resolve_data: Box::new(move |mime, bytes, o| match levels(&bytes) {
            Some(None) => None,
            _levels => data(mime, bytes, o),
        }),
        resolve_string: Box::new(move |href, o| match std::fs::read(o.get_abs_path(std::path::Path::new(href))).ok().and_then(|b| levels(&b)) {
            Some(None) => None,
            _levels => string(href, o),
        }),
    };
    usvg::Tree::from_xmltree(&doc, &usvg::Options { image_href_resolver: resolver, ..options })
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
