//! What usvg would do to read an SVG, counted before it reads it (`svg_limit`): how many levels deep it
//! goes down, through its elements one inside the other and those they name, how many times it goes
//! through them, and how many bytes it makes.

use std::collections::HashMap;

use resvg::usvg::roxmltree::{Document, Node, NodeId};

use super::svg_limit::{BLANKS, SVG_MAX_DEPTH};
use super::svg_made;

/// The properties by which an element names one that usvg goes down into while it reads the first
/// (`url(#name)`). The first `ALONE` hold for the element alone, the others for all inside it.
const NAMING: [&str; 8] = ["clip-path", "mask", "filter", "fill", "stroke", "marker-start", "marker-mid", "marker-end"];
const ALONE: usize = 3;
/// The marker of `NAMING` drawn at each vertex, and what is named by its address instead.
const MIDDLE: usize = 6;
const ADDRESS: usize = NAMING.len();
/// The elements those can name; of any other, a gradient too, usvg reads no elements.
const NAMED: [&str; 5] = ["clipPath", "mask", "filter", "pattern", "marker"];
/// The bytes of a stop of a gradient, copied with it.
const STOP: u64 = 16;
/// The elements that name another by its address, `<use>` apart.
const BY_ADDRESS: [&str; 4] = ["feImage", "pattern", "filter", "textPath"];

/// What usvg would do to read an SVG: how many levels deep it goes down by recursion, how many
/// times it (and resvg after) goes through an element, how many bytes it makes beyond those of
/// each element once. Never fewer than it does; a number that ends stands for all beyond it.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Work {
    pub levels: u32,
    pub passes: u32,
    pub bytes: u64,
    /// The bytes of each element once, which `bytes` leaves out.
    pub once: u64,
    /// How many times a pattern with a picture that may be an SVG is copied, with that SVG.
    pub copies: u32,
    /// The bytes of one more copy of it as already made, and whether it holds such a picture.
    copied: u64,
    pictured: bool,
}

/// The work of `doc`, counted without a recursion (the parser has none either). A `<use>` holds a copy
/// of what it names. A clip path, a mask, a pattern, a marker or a filter is read inside the reading
/// of what names it (audit 0.80.0, N25.d1): a chain of them, flat in the file, overflowed the stack.
/// Each is gone through again at each use, and most are made again, a marker at each vertex (E.16,
/// E.20): each naming the next twice, 40 of them were 2^40 times. One that names itself, by others or
/// not, counts once: usvg leaves the ring open, or stops at its own limit (`svg_tree`). The values
/// of a style sheet are copied for each element (E.17). `None`: style sheets beyond what
/// `svg_made` allows them.
/// The SVGs of a Fedora system (3,102, by 10,331 names) are at most 17 levels deep.
pub(super) fn svg_work(doc: &Document) -> Option<Work> {
    let size = doc.descendants().map(|n| n.id().get_usize() + 1).max().unwrap_or(0);
    let mut nested = vec![0u32; size];
    for n in doc.descendants().filter(Node::is_element) {
        let levels = 1 + n.parent().map_or(0, |p| nested[p.id().get_usize()]);
        // Already too deep; below, no element has more around it than this.
        if levels as usize > SVG_MAX_DEPTH {
            return Some(Work { levels, ..Work::default() });
        }
        nested[n.id().get_usize()] = levels;
    }
    let links = Links::of(doc, &nested)?;
    drop(nested);
    // Tarjan's groups of places that lead to each other, each counted once all it leads to is.
    let places = 2 * size + links.names.len();
    let (mut low, mut works, mut seen) = (vec![0u32; places], vec![NOT_YET; places], 0);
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
            let to = ways.pop().map_or(0, |w: Way| w.to as usize);
            match low[to] {
                0 => entered = Some(to as u32),
                l if works[to].levels == NOT_YET.levels => low[place as usize] = low[place as usize].min(l),
                _counted => {}
            }
            continue;
        }
        stack.pop();
        if low[place as usize] == order {
            let group = open.split_off(open.iter().rposition(|p| *p == place).unwrap_or(0));
            let work = links.together(&group, &works, &mut ways);
            group.iter().for_each(|p| works[*p as usize] = work);
        } else if let Some((around, ..)) = stack.last() {
            low[*around as usize] = low[*around as usize].min(low[place as usize]);
        }
    }
    let all = works[root as usize];
    // The vertices of each only as many as its text can write: those of a huge arc are beyond.
    let written = |n: Node| n.attributes().filter(|a| matches!(a.name(), "d" | "points")).map(|a| a.value().len()).sum::<usize>() as u32 + 32;
    // The letters of each only its own: those a `tref` takes from elsewhere are beyond.
    let once = doc.descendants().filter(Node::is_element).map(|n| svg_made::bytes(n, links.alone_vertices(n).min(written(n)), svg_made::letters(n))).fold(0, u64::saturating_add);
    Some(Work { bytes: if all.bytes == u64::MAX { all.bytes } else { all.bytes.saturating_sub(once) }, once, ..all })
}

/// The work of a place not counted yet.
const NOT_YET: Work = Work { levels: u32::MAX, passes: 0, bytes: 0, once: 0, copies: 0, copied: 0, pictured: false };

/// What usvg does with an element each time it is named, from least to most.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Made {
    /// Made once for all, and kept by its name.
    Kept,
    /// Made once, and copied for each shape it paints.
    Copied,
    Again,
}

/// A way from a place to another.
struct Way {
    to: u32,
    /// From the bottom of what is inside, by a value that holds for it too.
    inherited: bool,
    /// How many times it is gone.
    times: u32,
    made: Made,
}

/// What leads to what in an SVG, by places: its elements, each by its number; then, as many again, each
/// element as read by its name, whose paint is that of what is around it; then `names`.
struct Links<'a, 'input> {
    doc: &'a Document<'input>,
    size: usize,
    /// The first element of each name, as `<use>` finds it.
    first: HashMap<&'a str, Node<'a, 'input>>,
    /// `largest` of the SVG.
    across: f64,
    /// `letter_most` of the SVG.
    letter: f64,
    /// Whether anything is painted by `context-fill` or `context-stroke`: usvg copies that paint for
    /// each shape, whatever its units.
    context: bool,
    /// For each `tref`, the letters it takes from what it names.
    said: HashMap<u32, u64>,
    /// For each element, how many it holds, itself and those of `<use>` included, how many vertices,
    /// and how many times a paint it takes is copied (`paints`).
    within: Vec<[u32; 3]>,
    /// The bytes the style sheets add to each element.
    styled: Vec<u64>,
    /// The bytes of what each element says for all the shapes inside it, copied for each: the stops
    /// of a gradient, long lists of dashes and of fonts.
    shared: Vec<u64>,
    /// What each element names, by which of `NAMING` (or `ADDRESS`), in order of element.
    named: Vec<(u32, u32, usize)>,
    /// From which of `NAMING` on a value holds for what is inside too.
    alone: usize,
    /// A name, which leads to the elements that have it (usvg takes the last of those it reads), with
    /// the most any of them is `Made`; or a value of several names.
    names: Vec<(Vec<u32>, Made)>,
}

impl<'a, 'input> Links<'a, 'input> {
    fn of(doc: &'a Document<'input>, nested: &[u32]) -> Option<Self> {
        let size = nested.len();
        let sheets = svg_made::sheets(doc)?;
        let mut sheet = simplecss::StyleSheet::new();
        sheets.iter().for_each(|text| sheet.parse_more(text));
        let letter = letter(doc, &sheet);
        let context = sheets.iter().map(String::as_str).chain(doc.descendants().flat_map(|n| n.attributes()).map(|a| a.value())).any(|v| v.contains("context-"));
        let mut links = Links { doc, size, first: HashMap::new(), across: svg_made::largest(doc, letter), letter, context, said: HashMap::new(), within: Vec::new(), styled: vec![0; size], shared: vec![0; size], named: Vec::new(), alone: ALONE, names: Vec::new() };
        // Each name, its place and whether any element may be read by it.
        let mut names = HashMap::<&str, (u32, bool)>::new();
        for n in doc.descendants().filter(Node::is_element) {
            if let Some(id) = n.attribute("id") {
                links.first.entry(id).or_insert(n);
            }
            if NAMED.contains(&n.tag_name().name()) {
                ids(n).for_each(|id| _ = names.entry(id).or_insert_with(|| (links.name(Vec::new(), Made::Kept), false)));
            }
            if let Some(id) = address(n).filter(|_| BY_ADDRESS.contains(&n.tag_name().name())) {
                let name = names.entry(id).or_insert_with(|| (links.name(Vec::new(), Made::Kept), false));
                name.1 = true;
                links.named.push((n.id().get(), name.0, ADDRESS));
            }
        }
        links.said = links.taken();
        links.within = links.within();
        let elements = nested.iter().filter(|d| **d > 0).count().max(1);
        let made = links.within[doc.root_element().id().get_usize()][0];
        if !svg_made::matched_in_time(&sheet, nested, (f64::from(made) / elements as f64).max(1.0)) {
            return None;
        }
        links.read(&names, &sheet);
        Some(links)
    }

    /// What each element says, by its attributes, by the rules of `sheet` and by its `style`: `named`,
    /// `styled`, `shared`, and the elements of each of `names`.
    fn read(&mut self, names: &HashMap<&str, (u32, bool)>, sheet: &simplecss::StyleSheet) {
        let stops = stops(self.doc, self.context);
        let shared = |name: &str, value: &str| match name {
            "fill" | "stroke" => named_in(value).filter_map(|name| stops.get(name)).copied().max().unwrap_or(0),
            _ if name == "stroke-dasharray" || name.starts_with("font") => svg_made::long(name, value),
            _ => 0,
        };
        let declared = |links: &mut Self, d: &simplecss::Declaration| links.declared(d, names);
        let rules: Vec<_> = sheet.rules.iter().map(|r| (&r.selector, r.declarations.iter().flat_map(|d| declared(self, d)).collect::<Vec<_>>(), svg_made::copied(r), r.declarations.iter().map(|d| shared(d.name, d.value)).sum::<u64>())).collect();
        for n in self.doc.descendants().filter(Node::is_element) {
            let i = n.id().get();
            for (place, any) in ids(n).filter_map(|id| names.get(id)) {
                if *any || NAMED.contains(&n.tag_name().name()) {
                    let made = made(n, self.context);
                    let name = &mut self.names[*place as usize - 2 * self.size];
                    name.0.push(i + self.size as u32);
                    name.1 = name.1.max(made);
                }
            }
            // As usvg: the attributes, the style sheets, the `style`, each over the one before unless
            // that is `!important`. A value that names nothing is as if not there: never fewer names.
            let mut values = [None::<(u32, bool)>; NAMING.len()];
            for a in n.attributes().filter(|a| NAMING.contains(&a.name())) {
                for (k, value) in declared(self, &simplecss::Declaration { name: a.name(), value: a.value(), important: false }) {
                    values[k].get_or_insert(value);
                }
            }
            let mut later = Vec::new();
            let mut said = n.attributes().map(|a| shared(a.name(), a.value())).sum::<u64>();
            for (_, declared, bytes, more) in rules.iter().filter(|(selector, ..)| selector.matches(&Element(n))) {
                self.styled[i as usize] += bytes;
                said += more;
                later.extend_from_slice(declared);
            }
            for d in simplecss::DeclarationTokenizer::from(n.attribute("style").unwrap_or_default()) {
                said += shared(d.name, d.value);
                later.extend(declared(self, &d));
            }
            self.shared[i as usize] = said;
            for (k, value) in later {
                if values[k].is_none_or(|(_, important)| !important) {
                    values[k] = Some(value);
                }
            }
            self.named.extend(values.iter().enumerate().filter_map(|(k, v)| Some((i, (*v)?.0, k))));
        }
        self.named.sort_unstable();
    }

    /// For each `tref`, all the text of the first element of a name it says, by either address.
    fn taken(&self) -> HashMap<u32, u64> {
        let (mut whole, mut taken) = (HashMap::<u32, u64>::new(), HashMap::new());
        for n in self.doc.descendants().filter(|n| n.has_tag_name("tref")) {
            let named = n.attributes().filter(|a| a.name() == "href").filter_map(|a| self.first.get(a.value().trim_matches(BLANKS).strip_prefix('#')?));
            let most = named.map(|to| *whole.entry(to.id().get()).or_insert_with(|| svg_made::said(*to))).max();
            taken.extend(most.map(|m| (n.id().get(), m)));
        }
        taken
    }

    /// `within`, from the elements that hold no others up.
    fn within(&self) -> Vec<[u32; 3]> {
        let mut within = vec![[0; 3]; self.size];
        let mut opened = vec![false; self.size];
        let mut stack = vec![(self.doc.root_element(), false)];
        while let Some((n, counted_below)) = stack.pop() {
            let i = n.id().get_usize();
            let below = n.children().filter(Node::is_element).chain(self.used(n));
            if counted_below {
                let own = [1, svg_made::vertices(n, self.across, self.letter), svg_made::paints(n)];
                within[i] = below.map(|c| within[c.id().get_usize()]).fold(own, |a, b| std::array::from_fn(|k| a[k].saturating_add(b[k])));
            } else if !opened[i] {
                opened[i] = true;
                stack.push((n, true));
                stack.extend(below.map(|c| (c, false)));
            }
        }
        within
    }

    /// The letters usvg lays out for `n`: its own, or those a `tref` takes if they are more.
    fn letters(&self, n: Node) -> u64 {
        svg_made::letters(n).max(self.said.get(&n.id().get()).copied().unwrap_or(0))
    }

    /// The work of `n` alone, apart from what it leads to.
    fn alone(&self, n: Node) -> Work {
        let i = n.id().get_usize();
        let letters = self.letters(n);
        // What it says for all the shapes inside it.
        let shared = self.shared[i].saturating_mul(self.within[i][2].into());
        let mut passes = 1u32;
        // The pieces of a text placed by an `x` or a `y` start a text of their own.
        if n.has_tag_name("text") {
            let all = n.descendants().filter(Node::is_element).map(|e| self.letters(e)).fold(0, u64::saturating_add);
            let spans = n.descendants().filter(|e| e.is_element() && !e.has_attribute("x") && !e.has_attribute("y")).count() + 1;
            passes = passes.saturating_add(svg_made::text_passes(all, spans as u64));
        }
        // usvg looks for what a `tref` names among all the nodes, each time.
        if n.has_tag_name("tref") {
            passes = passes.saturating_add((self.size / 64) as u32);
        }
        let bytes = svg_made::bytes(n, self.alone_vertices(n), letters).saturating_add(self.styled[i]).saturating_add(shared);
        Work { levels: 1, passes, bytes, copied: svg_made::copy(n, letters).saturating_add(shared), pictured: svg_made::pictured(n), ..Work::default() }
    }

    /// The vertices of `n` alone, those of what is inside it aside.
    fn alone_vertices(&self, n: Node) -> u32 {
        let below = n.children().filter(Node::is_element).chain(self.used(n)).map(|c| self.within[c.id().get_usize()][1]).fold(0, u32::saturating_add);
        self.within[n.id().get_usize()][1].saturating_sub(below)
    }

    /// The work of the places of `group`, which lead to each other and to others whose `works` are
    /// counted. `ways`: room for theirs, left as it was.
    fn together(&self, group: &[u32], works: &[Work], ways: &mut Vec<Way>) -> Work {
        let start = ways.len();
        let mut all = Work::default();
        // One name that leads to itself is not followed again; several may be, each inside the others.
        let several = group.iter().filter(|p| (self.size..2 * self.size).contains(&(**p as usize))).count() > 1;
        let mut again = 1u32;
        for p in group {
            if let Some(n) = self.element(*p) {
                let own = self.alone(n);
                all.levels = all.levels.saturating_add(own.levels);
                all.passes = all.passes.saturating_add(own.passes);
                all.bytes = all.bytes.saturating_add(own.bytes);
                all.copied = all.copied.saturating_add(own.copied);
                all.pictured |= own.pictured;
            }
            self.from(*p, ways);
            let (mut inside, mut after, mut inner) = (0, 0, 0u32);
            for way in ways.drain(start..) {
                let work = works[way.to as usize];
                if work.levels == NOT_YET.levels {
                    if several || (way.to as usize) < self.size {
                        inner = inner.saturating_add(way.times);
                    }
                    continue;
                }
                let most = if way.inherited { &mut after } else { &mut inside };
                *most = work.levels.max(*most);
                all.passes = all.passes.saturating_add(work.passes.saturating_mul(way.times));
                let times = |n: u64| n.saturating_mul(way.times.into());
                match way.made {
                    Made::Kept => {}
                    // A copy of what is painted with it shares it.
                    Made::Copied => {
                        all.bytes = all.bytes.saturating_add(times(work.copied));
                        all.copies = all.copies.saturating_add(if work.pictured { way.times } else { 0 });
                    }
                    Made::Again => {
                        all.bytes = all.bytes.saturating_add(times(work.bytes));
                        all.copied = all.copied.saturating_add(times(work.copied));
                        all.copies = all.copies.saturating_add(work.copies.saturating_mul(way.times));
                        all.pictured |= work.pictured;
                    }
                }
            }
            all.levels = all.levels.saturating_add(inside).saturating_add(after);
            again = again.saturating_mul(inner.max(1));
        }
        let times = |n: u64| n.saturating_mul(again.into());
        Work { levels: all.levels.min(NOT_YET.levels - 1), passes: all.passes.saturating_mul(again), bytes: times(all.bytes), copies: all.copies.saturating_mul(again), copied: times(all.copied), ..all }
    }

    /// A new place that leads to `to`.
    fn name(&mut self, to: Vec<u32>, made: Made) -> u32 {
        self.names.push((to, made));
        (2 * self.size + self.names.len() - 1) as u32
    }

    /// The element of a place, if it is one.
    fn element(&self, place: u32) -> Option<Node<'a, 'input>> {
        ((place as usize) < self.size).then(|| self.doc.get_node(NodeId::new(place))).flatten()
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
        // Each as many times as it is said: a list of filters may name one again.
        let to: Vec<_> = named_in(d.value).filter_map(|name| Some(names.get(name)?.0)).collect();
        let place = match to[..] {
            [] => return Vec::new(),
            [one] => one,
            _ => self.name(to, Made::Again),
        };
        which.map(|k| (k, (place, d.important))).collect()
    }

    /// The ways from `place`, added to `ways`.
    fn from(&self, place: u32, ways: &mut Vec<Way>) {
        let (i, size) = (place as usize, self.size);
        let once = |to: u32| Way { to, inherited: false, times: 1, made: Made::Again };
        if i >= 2 * size {
            ways.extend(self.names[i - 2 * size].0.iter().map(|to| once(*to)));
        } else if let Some(n) = self.element(place) {
            ways.extend(n.children().filter(Node::is_element).map(|c| once(c.id().get())));
            ways.extend(self.used(n).map(|t| once(t.id().get())));
            ways.extend(self.named(place, self.within[i]));
        } else {
            let own = place - size as u32;
            ways.push(once(own));
            let around = self.element(own).into_iter().flat_map(|n| n.ancestors().skip(1));
            ways.extend(around.flat_map(|a| self.named(a.id().get(), self.within[i - size])).filter(|way| way.inherited));
        }
    }

    /// The ways by what the element `i` names, gone from as many elements, vertices and paints as `within`.
    fn named(&self, i: u32, within: [u32; 3]) -> impl Iterator<Item = Way> {
        let start = self.named.partition_point(|(e, ..)| *e < i);
        self.named[start..].iter().take_while(move |(e, ..)| *e == i).map(move |&(_, to, k)| {
            let inherited = k != ADDRESS && k >= self.alone;
            let times = match k {
                MIDDLE => within[1],
                // `fill` and `stroke`.
                3 | 4 => within[2],
                _ if inherited => within[0],
                _ => 1,
            };
            let made = if k == ADDRESS { Made::Again } else { self.names.get(to as usize - 2 * self.size).map_or(Made::Again, |(_, made)| *made) };
            Way { to, inherited, times, made }
        })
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

/// `svg_made::letter_most` of `doc`: every size of the letters said, by an attribute, a `style` or
/// a style sheet (`sheet`).
fn letter(doc: &Document, sheet: &simplecss::StyleSheet) -> f64 {
    fn size_of<'s>(d: simplecss::Declaration<'s>) -> Option<&'s str> {
        match d.name {
            "font-size" => Some(d.value),
            // The short way to say it, with the rest: as a size without a limit.
            "font" => Some("1e39"),
            _ => None,
        }
    }
    let styles = doc.descendants().filter_map(|n| n.attribute("style")).flat_map(simplecss::DeclarationTokenizer::from).filter_map(size_of);
    let said = doc.descendants().filter_map(|n| n.attribute("font-size")).chain(styles).map(|v| (v, false));
    let ruled = sheet.rules.iter().flat_map(|r| &r.declarations).filter_map(|d| size_of(*d)).map(|v| (v, true));
    svg_made::letter_most(said.chain(ruled))
}

/// The bytes of the stops of each gradient measured on what it paints (the default), or of all with
/// `context`, by its names: usvg copies it, with its stops, for each shape it paints (2,000 stops on
/// 2,000 shapes held 48 MB). One that takes its stops from another counts as the one with most.
fn stops<'a>(doc: &'a Document, context: bool) -> HashMap<&'a str, u64> {
    let gradient = |n: &Node| matches!(n.tag_name().name(), "linearGradient" | "radialGradient");
    let own = |n: Node| n.children().filter(|c| c.has_tag_name("stop")).count() as u64;
    let most = doc.descendants().filter(gradient).map(own).max().unwrap_or(0);
    let mut stops = HashMap::new();
    for n in doc.descendants().filter(gradient).filter(|n| context || n.attribute("gradientUnits") != Some("userSpaceOnUse")) {
        let copied = STOP * if own(n) == 0 && address(n).is_some() { most } else { own(n) };
        ids(n).for_each(|id| _ = stops.entry(id).and_modify(|s: &mut u64| *s = copied.max(*s)).or_insert(copied));
    }
    stops
}

/// What usvg does with `n`, a clip path, a mask, a pattern…, each time it is named. One measured on what
/// it is put on (a pattern is, unless it says not; or what it takes the rest from may be) is not kept.
fn made(n: Node, context: bool) -> Made {
    let units = |name: &str| n.attribute(name);
    let kept = match n.tag_name().name() {
        "pattern" if !context && units("patternUnits") == Some("userSpaceOnUse") && units("patternContentUnits") != Some("objectBoundingBox") && address(n).is_none() => true,
        "pattern" => return Made::Copied,
        "clipPath" => units("clipPathUnits") != Some("objectBoundingBox"),
        "mask" => units("maskUnits") == Some("userSpaceOnUse") && units("maskContentUnits") != Some("objectBoundingBox"),
        _ => false,
    };
    if kept { Made::Kept } else { Made::Again }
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
    use super::super::svg_limit::{SVG_MADE_FLOOR, SVG_MAX_DEPTH, SVG_MOST_PASSES};
    use resvg::usvg::roxmltree::{Document, ParsingOptions};

    fn depth(body: &str) -> usize {
        let text = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10">{body}</svg>"#);
        super::svg_work(&Document::parse_with_options(&text, ParsingOptions::default()).unwrap()).unwrap().levels as usize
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

    /// The work of the SVG of `body`, and its text.
    fn work(body: &str) -> (super::Work, String) {
        let text = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10">{body}</svg>"#);
        let beyond = super::Work { levels: 1, passes: u32::MAX, bytes: u64::MAX, ..super::Work::default() };
        (super::svg_work(&Document::parse_with_options(&text, ParsingOptions::default()).unwrap()).unwrap_or(beyond), text)
    }

    const SQUARE: &str = r#"<rect width="1" height="1"/>"#;

    /// Audit 0.80.0, E.16: patterns, masks and clip paths each used twice by the one before (made up
    /// here): 40 of them are gone through 2^40 times. Only counted: usvg would not come back.
    #[test]
    fn e16_each_used_twice_is_beyond_the_passes() {
        let pattern = |inside: &dyn Fn(usize) -> String| chain(40, |k, next| format!(r#"<pattern id="r{k}" width="1" height="1">{}</pattern>"#, inside(next)), r##"fill="url(#r0)""##);
        let cases = [
            ("fill and stroke", pattern(&|next| format!(r##"<rect width="1" height="1" fill="url(#r{next})" stroke="url(#r{next})"/>"##))),
            ("two squares", pattern(&|next| format!(r##"<rect width="1" height="1" fill="url(#r{next})"/>"##).repeat(2))),
            ("a group of two", pattern(&|next| format!(r##"<g fill="url(#r{next})">{SQUARE}{SQUARE}</g>"##))),
            ("around", chain(40, |k, next| format!(r##"<g fill="url(#r{next})"><pattern id="r{k}" width="1" height="1">{SQUARE}{SQUARE}</pattern></g>"##), r##"fill="url(#r0)""##)),
            ("mask", chain(40, |k, next| format!(r##"<mask id="r{k}">{0}{0}</mask>"##, format!(r##"<rect width="1" height="1" mask="url(#r{next})"/>"##)), r##"mask="url(#r0)""##)),
            ("clip", chain(40, |k, next| format!(r##"<clipPath id="r{k}">{0}{0}</clipPath>"##, format!(r##"<rect width="1" height="1" clip-path="url(#r{next})"/>"##)), r##"clip-path="url(#r0)""##)),
            // Each leads back to the first too: usvg leaves only that way out.
            ("ring", pattern(&|next| format!(r##"<rect width="1" height="1" fill="url(#r{next})" stroke="url(#r{next})"/><rect width="1" height="1" fill="url(#r0)"/>"##))),
        ];
        let few: Vec<_> = cases.iter().map(|(what, body)| (*what, work(body).0)).filter(|(_, w)| w.passes as usize <= SVG_MOST_PASSES).collect();
        assert!(few.is_empty(), "counted too few passes: {few:?}");
    }

    /// Audit 0.80.0, E.34: texts usvg would lay out for a long time (made up here) are beyond the
    /// passes: one of 200,000 letters, one of 10,000 pieces, 200 `tref` of 2,000 letters in one text.
    /// Only counted. Texts as programs write them are far from the limit.
    #[test]
    fn e34_long_texts_are_beyond_the_passes() {
        let cases = [
            ("letters", format!("<text>{}</text>", "abcdefghij".repeat(20_000))),
            ("pieces", format!("<text>{}</text>", "<tspan>a</tspan>".repeat(10_000))),
            ("tref", format!(r##"<text id="t">{}</text><text>{}</text>"##, "x".repeat(2000), r##"<tref xlink:href="#t"/>"##.repeat(200))),
        ];
        let few: Vec<_> = cases.iter().map(|(what, body)| (*what, work(body).0)).filter(|(_, w)| w.passes as usize <= SVG_MOST_PASSES).collect();
        assert!(few.is_empty(), "counted too few passes: {few:?}");
        // 5,000 lines of 20 letters; 20 texts of 300 pieces each placed by itself, as a PDF made an SVG has.
        let written = [
            ("lines", r#"<text y="5">abcdefghij abcdefghij</text>"#.repeat(5000)),
            ("placed", format!("<text>{}</text>", r#"<tspan x="1" y="1">abcdefghij</tspan>"#.repeat(300)).repeat(20)),
        ];
        for (what, body) in &written {
            let w = work(body).0;
            assert!((w.passes as usize) < SVG_MOST_PASSES / 8, "{what}: {w:?}");
        }
    }

    /// Those of `cases` for which fewer bytes are counted than usvg holds, 64 for each byte of the
    /// text and 1 MiB apart.
    fn fewer(cases: &[(&'static str, String)]) -> Vec<&'static str> {
        // The system's fonts loaded once, out of the measure.
        drop(crate::decode::usvg_options());
        let mut few = Vec::new();
        for (what, body) in cases {
            let (counted, text) = work(body);
            let (_, held) = crate::test_alloc::peak(|| drop(resvg::usvg::Tree::from_str(&text, &crate::decode::usvg_options())));
            println!("e20 {what}: {counted:?}, {held} bytes held for a text of {}", text.len());
            assert!(held > 2 << 20, "{what}: only {held} bytes, not a test");
            if counted.bytes + 64 * (text.len() as u64) + (1 << 20) < held as u64 {
                few.push(*what);
            }
        }
        few
    }

    /// Audit 0.80.0, E.20: the paint of a text (made up here) is copied for each piece placed by itself,
    /// here each letter, more than once.
    #[test]
    fn e20_paint_of_a_text_no_fewer_than_usvg_holds() {
        let text = format!(r##"<text x="{}" font-family="sans-serif" fill="url(#p)">{}</text>"##, "1 ".repeat(100), "a".repeat(100));
        let cases = [("letters placed", format!(r#"<pattern id="p" width="1" height="1">{}</pattern>"#, SQUARE.repeat(100)) + &text.repeat(10))];
        let few = fewer(&cases);
        assert!(few.is_empty(), "counted fewer bytes than usvg holds: {few:?}");
    }

    /// Audit 0.80.0, E.17, E.20: a long value (made up here), taken by all inside a group or made again
    /// at each use.
    #[test]
    fn e20_long_values_no_fewer_than_usvg_holds() {
        let cases = [
            ("dashes of a group", format!(r#"<g stroke="red" stroke-dasharray="{}">{}</g>"#, "1 ".repeat(8000), r#"<path d="M0 0H9"/>"#.repeat(500))),
            ("fonts of a group", format!(r#"<g font-family="{}sans-serif">{}</g>"#, "a,".repeat(8000), "<text>a</text>".repeat(100))),
            ("table of a filter", format!(r#"<filter id="f"><feComponentTransfer><feFuncR type="table" tableValues="{}"/></feComponentTransfer></filter>"#, "1 ".repeat(8000)) + &r##"<rect width="1" height="1" filter="url(#f)"/>"##.repeat(500)),
        ];
        let few = fewer(&cases);
        assert!(few.is_empty(), "counted fewer bytes than usvg holds: {few:?}");
    }

    /// Audit 0.80.0, E.20: what usvg copies for each shape without an element of its own for it
    /// (files made up here): a pattern in units of the drawing, painted by `context-fill`; a long
    /// list of dashes; the functions of a filter.
    #[test]
    fn e20_values_copied_no_fewer_than_usvg_holds() {
        let used = |what: &str| what.to_owned() + &r##"<use href="#a" fill="url(#p)"/>"##.repeat(500);
        let cases = [
            ("context", used(&format!(r#"<pattern id="p" patternUnits="userSpaceOnUse" width="1" height="1">{}</pattern><defs><rect id="a" width="1" height="1" fill="context-fill"/></defs>"#, SQUARE.repeat(100)))),
            ("dashes", used(&format!(r#"<path id="a" d="M0 0H9" stroke="red" stroke-dasharray="{}"/>"#, "1 ".repeat(4000)))),
            ("functions", used(&format!(r#"<rect id="a" width="1" height="1" filter="{}"/>"#, "invert(1)".repeat(200)))),
        ];
        let few = fewer(&cases);
        assert!(few.is_empty(), "counted fewer bytes than usvg holds: {few:?}");
    }

    /// Audit 0.80.0, E.16, E.17, E.20: the bytes counted are no fewer than usvg holds, for small files
    /// that make it hold some MB (made up here): markers one in the other, drawn at each vertex;
    /// masks used twice; the values of a style sheet, copied for each element; arcs of a large
    /// radius; outlines copied by `<use>`; patterns and gradients copied for each shape.
    #[test]
    fn e20_bytes_no_fewer_than_usvg_holds() {
        let stops: String = (0..1000).map(|k| format!(r##"<stop offset="{}" stop-color="#{:06x}"/>"##, k as f32 / 1000.0, k * 4000)).collect();
        let zigzag = "M0 0".to_owned() + &"L1 1L2 0".repeat(10);
        let markers = |by: &str| (0..3).map(|k| format!(r##"<marker id="r{k}" overflow="visible"><path d="{zigzag}" {by}="url(#r{})" stroke="red"/></marker>"##, k + 1)).collect::<String>();
        let long = "x".repeat(16 << 10);
        let cases = [
            ("marker", markers("marker-mid") + &format!(r##"<path d="{zigzag}" marker-mid="url(#r0)" stroke="red"/>"##)),
            ("marker of a group", markers("marker-mid") + &format!(r##"<g style="marker:url(#r0)"><path d="{zigzag}" stroke="red"/></g>"##)),
            ("mask", chain(12, |k, next| format!(r##"<mask id="r{k}">{0}{0}</mask>"##, format!(r##"<rect width="1" height="1" fill="red" mask="url(#r{next})"/>"##)), "") + r##"<mask id="r12"><rect width="1" height="1" fill="red"/></mask><rect width="1" height="1" mask="url(#r0)"/>"##),
            ("style sheet", format!("<style>*{{font-family:{long}}}</style>{}", "<g/>".repeat(1024))),
            ("style sheet and use", format!(r#"<style>g{{font-family:{long}}}</style><g id="a">{}</g>{}"#, "<g/>".repeat(30), r##"<use href="#a"/>"##.repeat(30))),
            // 113 curves each: a radius beyond 2e13 counts as without end (`svg_made::ARC_MOST`).
            ("arc", format!(r#"<path d="M0 0{}"/>"#, "A1e12 1e12 0 1 1 1e12 1e12A1e12 1e12 0 1 1 0 0".repeat(12)).repeat(400)),
            ("circle", r#"<circle r="1e30"/>"#.repeat(20)),
            ("outline", format!(r##"<path id="a" d="{}"/>{}"##, "M0 0L1 1".repeat(1000), r##"<use href="#a"/>"##.repeat(200))),
            // Measured on what they paint, as they are unless they say otherwise: copied for each shape.
            ("pattern", format!(r#"<pattern id="p" width="1" height="1">{}</pattern>"#, SQUARE.repeat(100)) + &r##"<rect width="1" height="1" fill="url(#p)"/>"##.repeat(500)),
            ("gradient", format!(r#"<linearGradient id="g">{stops}</linearGradient>"#) + &r##"<rect width="1" height="1" fill="url(#g)"/>"##.repeat(1000)),
            ("gradient of a group", format!(r##"<linearGradient id="g">{stops}</linearGradient><g style="fill:url(#g)">{}</g>"##, SQUARE.repeat(1000))),
        ];
        let few = fewer(&cases);
        assert!(few.is_empty(), "counted fewer bytes than usvg holds: {few:?}");
    }

    /// Audit 0.80.0, E.16, E.17, E.20: what would take GB or years is beyond the limits. Only counted.
    #[test]
    fn e20_beyond_the_bytes() {
        let zigzag = "M0 0".to_owned() + &"L1 1L2 0".repeat(50);
        let long = " x".repeat(32 << 10);
        let cases = [
            ("marker", (0..6).map(|k| format!(r##"<marker id="r{k}"><path d="{zigzag}" marker-mid="url(#r{})"/></marker>"##, k + 1)).collect::<String>() + &format!(r##"<path d="{zigzag}" marker-mid="url(#r0)"/>"##)),
            ("style sheet", format!("<style>*{{font-family:{long}}}</style>{}", "<g/>".repeat(20_000))),
            ("arc without end", r#"<path d="M0 0A1e60 1e60 0 1 1 1e60 1e60"/>"#.into()),
            // Radii of 1 and 0.0001, too short to reach an end that far: kurbo stretches them.
            ("arc of a flat ellipse", r#"<path d="M0 0a1 1e-4 0 1 1 0 1e60"/>"#.into()),
            // All the text of what it names, for each `tref`: 300 times 2,000 letters.
            ("tref", format!(r##"<text id="t">{}</text>{}"##, "x".repeat(2000), r##"<text><tref xlink:href="#t"/></text>"##.repeat(300))),
            // The blanks kept are letters: 5,000 of them, used 100 times.
            ("blanks kept", format!(r##"<text id="t" xml:space="preserve">{}a</text>{}"##, " ".repeat(5000), r##"<use href="#t"/>"##.repeat(100))),
            ("values of many selectors", format!("<style>{}{{{}}}</style>", vec!["a"; 5000].join(","), "fill:red;".repeat(5000))),
            ("names around", "<style>z ".to_owned() + &"* ".repeat(30) + "{fill:red}</style>" + &"<g>".repeat(120) + &"</g>".repeat(120)),
        ];
        let few: Vec<_> = cases.iter().map(|(what, body)| (*what, work(body).0)).filter(|(_, w)| w.bytes <= SVG_MADE_FLOOR as u64).collect();
        assert!(few.is_empty(), "within the limit: {few:?}");
    }

    /// Audit 0.80.0, D581: no SVG of the system (`/usr/share`) or of the private collection
    /// (`EYECANSEE_TEST_FILES`) is refused, or loses a picture, by what `svg_work` and
    /// `svg_strokes` count; says the most of each limit any of them takes.
    #[test]
    #[ignore = "reads the SVGs of the system, /usr/share, and of EYECANSEE_TEST_FILES: a long check, by hand"]
    fn e16_real_svgs_are_all_read() {
        use crate::decode::svg_layers;
        use crate::decode::svg_strokes::{self, Strokes};
        fn pictures(group: &resvg::usvg::Group) -> usize {
            use resvg::usvg::{ImageKind, Node};
            let of = |n: &Node| match n {
                Node::Group(g) => pictures(g),
                Node::Image(i) => 1 + if let ImageKind::SVG(tree) = i.kind() { pictures(tree.root()) } else { 0 },
                _ => 0,
            };
            group.children().iter().map(of).sum()
        }
        let folders = ["/usr/share".to_owned()].into_iter().chain(std::env::var("EYECANSEE_TEST_FILES"));
        let out = std::process::Command::new("find").args(folders).args(["-xtype", "f", "(", "-iname", "*.svg", "-o", "-iname", "*.svgz", ")"]).output().unwrap();
        let (mut files, mut broken, mut refused) = (0, Vec::new(), Vec::new());
        let mut most = std::collections::BTreeMap::<&str, (u64, String)>::new();
        for path in String::from_utf8_lossy(&out.stdout).lines() {
            files += 1;
            let bytes = std::fs::read(path).unwrap();
            // As usvg alone reads it: its own limits, and all its pictures.
            let Ok(whole) = resvg::usvg::Tree::from_data(&bytes, &crate::decode::usvg_options()) else {
                broken.push(path.to_owned());
                continue;
            };
            let (mut drawn, mut painted) = (Strokes::default(), 0);
            match super::super::svg_tree(&bytes, crate::decode::usvg_options()) {
                Ok(tree) if pictures(tree.root()) == pictures(whole.root()) => {
                    // As `decode` draws it, with the long side of 2048 pixels.
                    let [w, h] = [tree.size().width(), tree.size().height()];
                    let scale = 2048.0 / w.max(h);
                    let (at, size) = (resvg::tiny_skia::Transform::from_scale(scale, scale), [w, h].map(|side| (side * scale).ceil() as u32));
                    match svg_strokes::fit(&tree, at, size) {
                        Ok(counted) => (drawn, painted) = (counted, svg_layers::layers(&tree, at, size).painted),
                        Err(why) => refused.push(format!("{path}: not drawn, {why:?}")),
                    }
                }
                other => refused.push(format!("{path}: {:?}", other.map(|_| "a picture left out"))),
            }
            let mut unzipped = Vec::new();
            let zipped = std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut unzipped).is_ok();
            let text = String::from_utf8(if zipped { unzipped } else { bytes }).unwrap();
            let doc = Document::parse_with_options(&text, ParsingOptions { allow_dtd: true, ..Default::default() }).unwrap();
            let work = super::svg_work(&doc).unwrap_or(super::Work { passes: u32::MAX, ..Default::default() });
            let texts = || doc.descendants().filter(|n| n.has_tag_name("text"));
            let letters = texts().map(|t| t.descendants().map(super::svg_made::letters).sum::<u64>()).max().unwrap_or(0);
            let pieces = texts().map(|t| t.descendants().filter(|e| e.is_element() && !e.has_attribute("x") && !e.has_attribute("y")).count()).max().unwrap_or(0);
            let seen = [("levels", work.levels.into()), ("passes", work.passes.into()), ("bytes", work.bytes), ("curves of an arc", super::svg_made::MOST_CURVES.take().into()), ("letters of a text", letters), ("pieces of a text", pieces as u64)];
            // In millionths of their limits.
            let share = |n: f64, most: f64| (n / most * 1e6) as u64;
            let strokes = [
                ("reach, millionths", share(drawn.reach.into(), svg_strokes::REACH_MOST.into())),
                ("outlines, millionths", share(drawn.outline as f64, svg_strokes::OUTLINE_MOST as f64)),
                ("dashes, millionths", share(drawn.dashes.into(), svg_strokes::DASHES_MOST.into())),
                ("painted, millionths", share(painted as f64, svg_layers::LAYERS_MOST.painted as f64)),
            ];
            for (what, n) in seen.into_iter().chain(strokes) {
                let so_far = most.entry(what).or_default();
                if n >= so_far.0 {
                    *so_far = (n, path.to_owned());
                }
            }
        }
        println!("REAL {files} files, {} usvg does not read: {broken:?}", broken.len());
        println!("REAL {} refused: {refused:#?}", refused.len());
        most.iter().for_each(|(what, (n, path))| println!("REAL most {what}: {n}, {path}"));
        assert!(refused.is_empty());
    }

    /// Audit 0.80.0, E.16, E.17, E.20: large files as programs write them (made up here) are far from
    /// the limits.
    #[test]
    fn e16_large_files_are_within_the_limits() {
        let rules: String = (0..400).map(|k| format!(".st{k}{{fill:#AABBCC;stroke:#000000;stroke-width:0.25;stroke-miterlimit:10;}}")).collect();
        let shapes = |n: usize, by: &dyn Fn(usize) -> String| (0..n).map(|k| format!(r#"<path d="M0 0H5V5z" {}/>"#, by(k))).collect::<String>();
        let hatched = |n| format!(r#"<pattern id="p" width="1" height="1">{}</pattern>"#, SQUARE.repeat(n)) + &shapes(10_000, &|_| r##"fill="url(#p)""##.into());
        let cases = [
            // A pattern of 40 elements on 10,000 shapes, measured on each: copied for each.
            ("hatched", hatched(40)),
            // Lengths by the size of the letters.
            ("rounded in em", r#"<rect width="9" height="9" rx="0.2em"/><circle r="1em"/>"#.repeat(1000)),
            // A style sheet and a title in a symbol used 300 times: words usvg lays out nowhere.
            ("words that are no text", format!(r##"<symbol id="s"><style>{rules}</style><title>{}</title>{SQUARE}</symbol>{}"##, "x".repeat(2000), r##"<use href="#s"/>"##.repeat(300))),
            ("illustrator", format!("<style>{rules}</style>") + &shapes(100_000, &|k| format!(r#"class="st{}""#, k % 400))),
            ("points of a chart", format!(r#"<defs><path id="m" d="{}"/></defs>"#, "M0 0C1 1 2 2 3 3".repeat(8)) + &r##"<g><use x="1" y="1" href="#m"/></g>"##.repeat(50_000)),
            ("arrows", r#"<marker id="a"><path d="M0 0L5 5L0 5z"/></marker>"#.to_owned() + &shapes(10_000, &|_| r##"marker-end="url(#a)""##.into())),
            // The pattern and the clip path inside the group they are for.
            ("inside", format!(r##"<g clip-path="url(#c)" fill="url(#p)"><defs><clipPath id="c">{SQUARE}</clipPath><pattern id="p" width="1" height="1">{}</pattern></defs>{}</g>"##, SQUARE.repeat(20), SQUARE.repeat(10_000))),
        ];
        for (what, body) in &cases {
            let (w, _) = work(body);
            println!("e16 {what}: {w:?}");
            assert!((w.passes as usize) < SVG_MOST_PASSES / 2 && w.bytes < SVG_MADE_FLOOR as u64 / 2 && w.levels < 32, "{what}: {w:?}");
        }
        // One of 100 elements (usvg holds 185 MB) is still read.
        let w = work(&hatched(100)).0;
        assert!(w.bytes < SVG_MADE_FLOOR as u64 && (w.passes as usize) < SVG_MOST_PASSES, "hatched by 100: {w:?}");
    }
}
