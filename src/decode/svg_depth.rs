//! How many levels deep usvg goes down in an SVG, counted before it reads it (`svg_limit`): its
//! elements one inside the other, and those they name.

use std::collections::HashMap;

use resvg::usvg::roxmltree::{Document, Node, NodeId};

use super::svg_limit::{BLANKS, SVG_MAX_DEPTH};

/// The properties by which an element names one that usvg goes down into while it reads the first
/// (`url(#name)`). The first `ALONE` hold for the element alone, the others for all inside it.
const NAMING: [&str; 8] = ["clip-path", "mask", "filter", "fill", "stroke", "marker-start", "marker-mid", "marker-end"];
const ALONE: usize = 3;
/// The elements those can name; of any other, a gradient too, usvg reads no elements.
const NAMED: [&str; 5] = ["clipPath", "mask", "filter", "pattern", "marker"];
/// The elements that name another by its address, `<use>` apart.
const BY_ADDRESS: [&str; 4] = ["feImage", "pattern", "filter", "textPath"];

/// The levels of `doc`, never fewer than usvg goes down by recursion, counted without one (the
/// parser has none either). A `<use>` holds a copy of what it names. A clip path, a mask, a
/// pattern, a marker or a filter is read inside the reading of what names it (audit 0.80.0, N25.d1):
/// a chain of them, flat in the file, overflowed the stack. One that names itself, by others or
/// not, counts once: usvg leaves the ring open, or stops at its own limit (`svg_tree`).
/// The 10,331 SVGs of a Fedora system are at most 17 levels deep.
pub(super) fn svg_depth(doc: &Document) -> usize {
    let size = doc.descendants().map(|n| n.id().get_usize() + 1).max().unwrap_or(0);
    let mut nested = vec![0u32; size];
    for n in doc.descendants().filter(Node::is_element) {
        let levels = 1 + n.parent().map_or(0, |p| nested[p.id().get_usize()]);
        // Already too deep; below, no element has more around it than this.
        if levels as usize > SVG_MAX_DEPTH {
            return levels as usize;
        }
        nested[n.id().get_usize()] = levels;
    }
    drop(nested);
    let links = Links::of(doc, size);
    // Tarjan's groups of places that lead to each other, each counted once all it leads to is.
    const NOT_YET: u32 = u32::MAX;
    let places = 2 * size + links.others.len();
    let (mut low, mut levels, mut seen) = (vec![0u32; places], vec![NOT_YET; places], 0);
    let (mut open, mut ways, mut stack) = (Vec::new(), Vec::new(), Vec::new());
    let root = doc.root_element().id().get();
    let mut entered = Some(root);
    loop {
        if let Some(place) = entered.take() {
            seen += 1;
            low[place as usize] = seen;
            open.push(place);
            stack.push((place, seen, ways.len()));
            links.from(place, &mut ways);
        }
        let Some(&(place, order, start)) = stack.last() else { break };
        if ways.len() > start {
            let (to, _) = ways.pop().unwrap_or_default();
            match low[to as usize] {
                0 => entered = Some(to),
                l if levels[to as usize] == NOT_YET => low[place as usize] = low[place as usize].min(l),
                _counted => {}
            }
            continue;
        }
        stack.pop();
        if low[place as usize] == order {
            let group = open.split_off(open.iter().rposition(|p| *p == place).unwrap_or(0));
            let mut all = 0u32;
            for p in &group {
                links.from(*p, &mut ways);
                let (mut inside, mut after) = (0, 0);
                for (to, inherited) in ways.drain(start..).filter(|(to, _)| levels[*to as usize] != NOT_YET) {
                    let most = if inherited { &mut after } else { &mut inside };
                    *most = levels[to as usize].max(*most);
                }
                all = all.saturating_add(u32::from((*p as usize) < size)).saturating_add(inside).saturating_add(after);
            }
            group.iter().for_each(|p| levels[*p as usize] = all.min(NOT_YET - 1));
        } else if let Some((around, ..)) = stack.last() {
            low[*around as usize] = low[*around as usize].min(low[place as usize]);
        }
    }
    levels[root as usize] as usize
}

/// What leads to what in an SVG, by places: its elements, each by its number; then, as many again, what
/// is around each element, whose paint an element read by its name takes; then `others`.
struct Links<'a, 'input> {
    doc: &'a Document<'input>,
    size: usize,
    /// The first element of each name, as `<use>` finds it.
    first: HashMap<&'a str, Node<'a, 'input>>,
    /// What each element names, by which of `NAMING` (0 by its address), in order of element.
    named: Vec<(u32, u32, usize)>,
    /// From which of `NAMING` on a value holds for what is inside too.
    alone: usize,
    /// A name, which leads to the elements that have it and to what is around them (usvg takes the
    /// last of those it reads), or a value of several names.
    others: Vec<Vec<(u32, bool)>>,
}

impl<'a, 'input> Links<'a, 'input> {
    fn of(doc: &'a Document<'input>, size: usize) -> Self {
        let mut links = Links { doc, size, first: HashMap::new(), named: Vec::new(), alone: ALONE, others: Vec::new() };
        // Each name, its place and whether any element may be read by it.
        let mut names = HashMap::<&str, (u32, bool)>::new();
        for n in doc.descendants().filter(Node::is_element) {
            if let Some(id) = n.attribute("id") {
                links.first.entry(id).or_insert(n);
            }
            if NAMED.contains(&n.tag_name().name()) {
                ids(n).for_each(|id| _ = names.entry(id).or_insert_with(|| (links.other(Vec::new()), false)));
            }
            if let Some(id) = address(n).filter(|_| BY_ADDRESS.contains(&n.tag_name().name())) {
                let name = names.entry(id).or_insert_with(|| (links.other(Vec::new()), false));
                name.1 = true;
                links.named.push((n.id().get(), name.0, 0));
            }
        }
        if names.is_empty() {
            return links;
        }
        let sheets: Vec<String> = sheets(doc).collect();
        let mut sheet = simplecss::StyleSheet::new();
        sheets.iter().for_each(|text| sheet.parse_more(text));
        let declared = |links: &mut Self, d: &simplecss::Declaration| links.declared(d, &names);
        let rules: Vec<_> = sheet.rules.iter().map(|r| (&r.selector, r.declarations.iter().flat_map(|d| declared(&mut links, d)).collect::<Vec<_>>())).filter(|(_, d)| !d.is_empty()).collect();
        for n in doc.descendants().filter(Node::is_element) {
            let i = n.id().get();
            for (place, any) in ids(n).filter_map(|id| names.get(id)) {
                if *any || NAMED.contains(&n.tag_name().name()) {
                    links.others[*place as usize - 2 * size].extend([(i, false), (i + size as u32, true)]);
                }
            }
            // As usvg: the attributes, the style sheets, the `style`, each over the one before unless
            // that is `!important`. A value that names nothing is as if not there: never fewer names.
            let mut values = [None::<(u32, bool)>; NAMING.len()];
            for a in n.attributes().filter(|a| NAMING.contains(&a.name())) {
                for (k, value) in declared(&mut links, &simplecss::Declaration { name: a.name(), value: a.value(), important: false }) {
                    values[k].get_or_insert(value);
                }
            }
            let sheet = rules.iter().filter(|(selector, _)| selector.matches(&Element(n))).flat_map(|(_, d)| d.iter().copied());
            let style: Vec<_> = simplecss::DeclarationTokenizer::from(n.attribute("style").unwrap_or_default()).flat_map(|d| declared(&mut links, &d)).collect();
            for (k, value) in sheet.chain(style) {
                if values[k].is_none_or(|(_, important)| !important) {
                    values[k] = Some(value);
                }
            }
            links.named.extend(values.iter().enumerate().filter_map(|(k, v)| Some((i, (*v)?.0, k))));
        }
        links.named.sort_unstable();
        links
    }

    /// A new place that leads to `to`.
    fn other(&mut self, to: Vec<(u32, bool)>) -> u32 {
        self.others.push(to);
        (2 * self.size + self.others.len() - 1) as u32
    }

    /// What `d` says of `NAMING`: which of them, and the place of what it names, with whether it is
    /// `!important`. One that takes the value of what is around it makes all hold for what is inside.
    fn declared(&mut self, d: &simplecss::Declaration, names: &HashMap<&str, (u32, bool)>) -> Vec<(usize, (u32, bool))> {
        let which = match d.name {
            "marker" => 5..NAMING.len(),
            name => match NAMING.iter().position(|n| *n == name) {
                Some(k) => k..k + 1,
                None => return Vec::new(),
            },
        };
        if d.value == "inherit" && which.start < ALONE {
            self.alone = 0;
        }
        let mut to: Vec<_> = named_in(d.value).filter_map(|name| Some((names.get(name)?.0, false))).collect();
        to.sort_unstable();
        to.dedup();
        let place = match to[..] {
            [] => return Vec::new(),
            [(one, _)] => one,
            _ => self.other(to),
        };
        which.map(|k| (k, (place, d.important))).collect()
    }

    /// The places `place` leads to, added to `ways`; `true`: from the bottom of the others, by a value
    /// that holds for what is inside.
    fn from(&self, place: u32, ways: &mut Vec<(u32, bool)>) {
        let (i, size) = (place as usize, self.size);
        if i >= 2 * size {
            ways.extend(&self.others[i - 2 * size]);
            return;
        }
        let Some(n) = self.doc.get_node(NodeId::new((i % size) as u32)) else { return };
        let named = |n: Node| {
            let (i, alone) = (n.id().get(), self.alone);
            let start = self.named.partition_point(|(e, ..)| *e < i);
            self.named[start..].iter().take_while(move |(e, ..)| *e == i).map(move |(_, to, k)| (*to, *k >= alone))
        };
        if i < size {
            ways.extend(n.children().filter(Node::is_element).map(|c| (c.id().get(), false)));
            ways.extend(self.used(n).map(|t| (t.id().get(), false)));
            ways.extend(named(n));
        } else if let Some(around) = n.parent_element() {
            ways.push((around.id().get() + size as u32, false));
            ways.extend(named(around).filter(|(_, inherited)| *inherited).map(|(to, _)| (to, false)));
        }
    }

    /// What `n`, a `<use>`, names, found as usvg finds it (audit 0.80.0, N25.2): the first element of
    /// that name. `None` if it is around `n`: usvg leaves it out.
    fn used(&self, n: Node) -> Option<Node<'a, 'input>> {
        let to = n.has_tag_name("use").then(|| self.first.get(address(n)?)).flatten()?;
        (!n.ancestors().any(|a| a.id() == to.id())).then_some(*to)
    }
}

/// The names of `n`, one unless it has an `xml:id` too.
fn ids<'a>(n: Node<'a, '_>) -> impl Iterator<Item = &'a str> {
    n.attributes().filter(|a| a.name() == "id").map(|a| a.value())
}

/// The name in the address of `n`: `href` before `xlink:href`, the blanks around it aside.
fn address<'a>(n: Node<'a, '_>) -> Option<&'a str> {
    let href = |space: Option<&str>| n.attributes().find(|a| a.name() == "href" && a.namespace() == space).map(|a| a.value());
    let address = href(None).or_else(|| href(Some("http://www.w3.org/1999/xlink")))?.trim_start_matches(BLANKS);
    address.strip_prefix('#')?.split(' ').next()
}

/// The names in the value of a property, each by `url(#name)`, in quotes or not.
fn named_in(value: &str) -> impl Iterator<Item = &str> {
    let mut rest = value;
    std::iter::from_fn(move || {
        loop {
            rest = rest.split_once("url")?.1.trim_start_matches(BLANKS);
            let Some(inside) = rest.strip_prefix('(').map(|r| r.trim_start_matches(BLANKS)) else { continue };
            let quote = inside.chars().next().filter(|c| matches!(c, '"' | '\''));
            let inside = quote.map_or(inside, |q| inside.trim_start_matches(q).trim_start_matches(BLANKS));
            let Some(name) = inside.strip_prefix('#') else { continue };
            let end = name.find(|c| quote.map_or(matches!(c, ' ' | ')'), |q| c == q)).unwrap_or(name.len());
            rest = &name[end..];
            return Some(name[..end].trim_end());
        }
    })
}

/// The texts of the style sheets of `doc`, those usvg takes.
fn sheets(doc: &Document) -> impl Iterator<Item = String> {
    let css = |n: &Node| n.has_tag_name("style") && n.attribute("type").is_none_or(|t| t.is_empty() || t.eq_ignore_ascii_case("text/css"));
    doc.descendants().filter(css).map(|n| n.children().filter(|c| c.is_text()).filter_map(|c| c.text()).collect())
}

/// An element as a style sheet picks it, the same way as in usvg.
struct Element<'a, 'input>(Node<'a, 'input>);

impl simplecss::Element for Element<'_, '_> {
    fn parent_element(&self) -> Option<Self> {
        self.0.parent_element().map(Element)
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.0.prev_sibling_element().map(Element)
    }

    fn has_local_name(&self, name: &str) -> bool {
        self.0.tag_name().name() == name
    }

    fn attribute_matches(&self, name: &str, operator: simplecss::AttributeOperator) -> bool {
        self.0.attribute(name).is_some_and(|value| operator.matches(value))
    }

    fn pseudo_class_matches(&self, class: simplecss::PseudoClass) -> bool {
        matches!(class, simplecss::PseudoClass::FirstChild) && self.prev_sibling_element().is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::super::svg_limit::SVG_MAX_DEPTH;
    use resvg::usvg::roxmltree::{Document, ParsingOptions};

    fn depth(body: &str) -> usize {
        let text = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10">{body}</svg>"#);
        super::svg_depth(&Document::parse_with_options(&text, ParsingOptions::default()).unwrap())
    }

    /// `each(k, k + 1)` for each `k` up to `n`, then a square that `last` ties to the first.
    fn chain(n: usize, each: impl Fn(usize, usize) -> String, last: &str) -> String {
        (0..n).map(|k| each(k, k + 1)).collect::<String>() + &format!(r#"<rect width="1" height="1" {last}/>"#)
    }

    /// Audit 0.80.0, N25.d1: clip paths, masks, patterns, markers and filters each naming the next, flat
    /// in the file (made up here), are as many levels as usvg goes down by recursion, whatever way
    /// the name is given. Only counted: usvg, given one of these, would overflow the stack.
    #[test]
    fn n25_d1_chains_of_references_are_levels() {
        let square = r#"<rect width="1" height="1"/>"#;
        let cases = [
            ("clipPath", chain(1000, |k, next| format!(r##"<clipPath id="r{k}" clip-path="url(#r{next})">{square}</clipPath>"##), r##"clip-path="url(#r0)""##)),
            ("mask", chain(1000, |k, next| format!(r##"<mask id="r{k}" mask="url( '#r{next}' )">{square}</mask>"##), r##"mask="url(#r0)""##)),
            ("pattern", chain(1000, |k, next| format!(r##"<pattern id="r{k}"><rect width="1" height="1" fill="url(#r{next}) red"/></pattern>"##), r##"fill="url(#r0)""##)),
            ("style", chain(1000, |k, next| format!(r##"<pattern id="r{k}"><rect width="1" height="1" style="fill:red;stroke:url(#r{next})"/></pattern>"##), r##"style="stroke:url(#r0)""##)),
            ("marker", chain(1000, |k, next| format!(r##"<marker id="r{k}"><path d="M0 0H1" style="marker:url(#r{next})"/></marker>"##), r##"marker-end="url(#r0)""##)),
            ("template", chain(1000, |k, next| format!(r##"<pattern id="r{k}" xlink:href="#t{k}"/><pattern id="t{k}"><rect width="1" height="1" fill="url(#r{next})"/></pattern>"##), r##"fill="url(#r0)""##)),
            ("feImage", chain(1000, |k, next| format!(r##"<filter id="r{k}"><feImage href="#i{k}"/></filter><g id="i{k}" filter="blur(1) url(#r{next})">{square}</g>"##), r##"filter="url(#r0)""##)),
            // The class of each, by a style sheet.
            ("class", {
                let rules: String = (0..1000).map(|k| format!(".c{k}{{clip-path:url(#r{k})}}")).collect();
                format!("<style>{rules}</style>") + &chain(1000, |k, next| format!(r#"<clipPath id="r{k}" class="c{next}">{square}</clipPath>"#), r#"class="c0""#)
            }),
            // Painted as what is around the pattern says, itself in no pattern.
            ("around", chain(1000, |k, next| format!(r##"<g fill="url(#r{next})"><pattern id="r{k}">{square}</pattern></g>"##), r##"fill="url(#r0)""##)),
            ("inherit", chain(1000, |k, next| format!(r##"<g clip-path="url(#r{next})"><clipPath id="r{k}" clip-path="inherit">{square}</clipPath></g>"##), r##"clip-path="url(#r0)""##)),
            // Few patterns, but each painted at the bottom of 40 groups that take their paint from the first.
            ("groups", chain(20, |k, next| format!(r##"<pattern id="r{k}"><g fill="url(#r{next})">{}{square}{}</g></pattern>"##, "<g>".repeat(40), "</g>".repeat(40)), r##"fill="url(#r0)""##)),
            // Each named again before by one that ends the chain: usvg takes the last of a name.
            ("twice", (0..1000).map(|k| format!(r#"<mask id="r{k}"/>"#)).collect::<String>() + &chain(1000, |k, next| format!(r##"<mask id="r{k}" mask="url(#r{next})">{square}</mask>"##), r##"mask="url(#r0)""##)),
        ];
        let few: Vec<_> = cases.iter().map(|(what, body)| (*what, depth(body))).filter(|(_, levels)| *levels <= SVG_MAX_DEPTH).collect();
        assert!(few.is_empty(), "counted too few levels: {few:?}");
    }

    /// Audit 0.80.0, N25.d1: files as drawing programs write them (made up here) stay far from the
    /// limit, however many clip paths and gradients they hold: each used by its own group.
    #[test]
    fn n25_d1_many_clip_paths_are_not_many_levels() {
        // Illustrator: a clip path and a gradient a drawing, tied by classes, one taking its shape by a `<use>`.
        let rules: String = (0..400).map(|k| format!(".c{k}{{clip-path:url(#p{k});}}.f{k}{{fill:url(#g{k});}}")).collect();
        let drawing = |k: usize| format!(r##"<g><defs><rect id="s{k}" width="5" height="5"/></defs><clipPath id="p{k}"><use xlink:href="#s{k}" style="overflow:visible;"/></clipPath><g class="c{k}"><linearGradient id="g{k}" xlink:href="#g0"><stop/></linearGradient><path class="f{k}" d="M0 0H5V5z"/></g></g>"##);
        let illustrator = format!("<style>{rules}</style>") + &(0..400).map(drawing).collect::<String>();
        // A clip path inside the group it cuts, a pattern inside the group it paints; groups cut one in the other.
        let inside = r##"<g clip-path="url(#a)" fill="url(#p)"><defs><clipPath id="a"><path d="M0 0H5V5z"/></clipPath><pattern id="p"><path d="M0 0H5V5z"/></pattern></defs><path d="M0 0H5V5z"/></g>"##;
        let cut: String = (0..30).map(|k| format!(r##"<clipPath id="n{k}"><path d="M0 0H5V5z"/></clipPath><g clip-path="url(#n{k})">"##)).collect::<String>() + r#"<path d="M0 0H5V5z"/>"# + &"</g>".repeat(30);
        for (what, body, most) in [("illustrator", illustrator.as_str(), 8), ("inside", inside, 12), ("cut", cut.as_str(), 34)] {
            let levels = depth(body);
            assert!((3..=most).contains(&levels), "{what}: {levels} levels");
        }
    }
}
