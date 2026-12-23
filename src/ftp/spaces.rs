//! The spaces before a name in the answer to LIST: the name's own, or the server's (SPX and SPC,
//! Piero, 19/12). `suppaftp` drops them all, so the photo ` x.jpg` was read as a second `x.jpg`, and
//! the folder ` x` as the link `x` beside it: what was asked of one was done to the other.
//!
//! One space ends the column before the name (after `<DIR>`, on Windows, ten); a server may put
//! more, the same for all the names after a column of the same width (`Front::column`). So if one
//! of those has none, the spaces of the others are their own. Where all have some, they are the
//! names' if without them two items would have one name, the server's if with them they would; and
//! otherwise the server is asked whether the name with the most of them is there (`read_list`): it
//! is only if they are the name's. MLSD writes the names whole: beside it, its names tell (`by_names`).

use std::collections::HashSet;

use super::listing::{self, Item};
use super::Server;
use crate::source::{BAD_NAME, Error, SILENT};

/// The spaces of a line of LIST before the name, until it is told whose they are.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Front {
    /// The width of the time or year before the name; on Windows, which of its forms the line has.
    column: usize,
    /// What `suppaftp` left out of the name: all that is before it, but the space (after `<DIR>`,
    /// the ten) that ends the column.
    lead: String,
}

/// The spaces between `<DIR>` and the name, as the FTP server of Windows (IIS) writes them.
const AFTER_DIR: usize = 10;

impl Front {
    /// Of the line `line`, read by `suppaftp` as the item `f`. `None`: other columns, not known.
    pub fn of(line: &str, f: &Item) -> Option<Front> {
        if line.starts_with(|c: char| c.is_ascii_digit()) {
            let before = line.strip_suffix(f.name.as_str())?;
            let all = &before[before.trim_end().len()..];
            let (column, own) = match f.dir {
                true if all.len() >= AFTER_DIR => (0, AFTER_DIR),
                true => (1, 1),
                false => (2, 1),
            };
            return Some(Front { column, lead: all.get(own..)?.to_string() });
        }
        let written = listing::written_name(line)?;
        let date = line[..line.len() - written.len()].trim_end();
        // A name of spaces only: `suppaftp` reads the last one.
        let start = written.find(|c: char| !c.is_whitespace()).or_else(|| Some(written.char_indices().next_back()?.0))?;
        let (lead, rest) = written.split_at(start);
        rest.starts_with(f.name.as_str()).then(|| Front { column: date.rsplit(' ').next().map_or(0, str::len), lead: lead.to_string() })
    }

    /// Other blanks (a no-break space) are always the name's.
    fn spaces(&self) -> usize {
        self.lead.len() - self.lead.trim_start_matches(' ').len()
    }
}

/// A column of a listing after which every name has spaces, not told from the lines alone.
pub(super) struct Doubt {
    column: usize,
    /// The spaces every name there has: the server's, if any is.
    pad: usize,
    /// The item with the most spaces, a file or a folder if one is, and the one with the least.
    most: Item,
    least: Item,
    /// Two items would be mistaken for one another if the spaces were taken for the wrong ones.
    mixed: bool,
}

/// The name of `f`, `pad` of its spaces the server's.
fn named(f: &Item, pad: usize) -> String {
    format!("{}{}", f.front.as_ref().map_or("", |front| &front.lead[pad..]), f.name)
}

fn spaces(f: &Item) -> usize {
    f.front.as_ref().map_or(0, Front::spaces)
}

/// The items after the column `column`, not told yet.
fn after(items: &[Item], column: usize) -> impl Iterator<Item = &Item> {
    items.iter().filter(move |f| f.front.as_ref().is_some_and(|front| front.column == column))
}

/// The names after `column` given their own spaces, `pad` of them the server's.
fn settle(items: &mut [Item], column: usize, pad: usize) {
    for f in items.iter_mut().filter(|f| f.front.as_ref().is_some_and(|front| front.column == column)) {
        f.name = named(f, pad);
        f.front = None;
        f.written = f.written.take().filter(|w| *w != f.name);
    }
}

/// The names of `items` told by the lines alone; the first column that they do not tell.
fn doubt(items: &mut [Item]) -> Option<Doubt> {
    let mut columns: Vec<usize> = items.iter().filter_map(|f| Some(f.front.as_ref()?.column)).collect();
    columns.sort_unstable();
    columns.dedup();
    columns.retain(|&column| {
        let bare = after(items, column).any(|f| spaces(f) == 0);
        if bare {
            settle(items, column, 0);
        }
        !bare
    });
    for column in columns {
        let pad = after(items, column).map(spaces).min()?;
        let told: HashSet<&str> = items.iter().filter(|f| f.front.is_none()).map(|f| f.name.as_str()).collect();
        let twice = |pad: usize| after(items, column).any(|f| told.contains(named(f, pad).as_str()));
        let (whole, cut) = (twice(0), twice(pad));
        if whole != cut {
            settle(items, column, if whole { pad } else { 0 });
            continue;
        }
        let mut names = HashSet::new();
        let mixed = cut || after(items, column).any(|f| !names.insert(f.name.as_str()));
        let most = after(items, column).max_by_key(|f| (spaces(f), !f.link))?.clone();
        let least = after(items, column).min_by_key(|f| (spaces(f), f.link))?.clone();
        return Some(Doubt { column, pad, most, least, mixed });
    }
    None
}

/// The names of `items`, the answer to LIST of a folder, told by `known`, the names MLSD gives there.
pub(super) fn by_names(items: &mut [Item], known: &[Item]) {
    while let Some(d) = doubt(items) {
        let whole = named(&d.most, 0);
        settle(items, d.column, if known.iter().any(|f| f.name == whole) { 0 } else { d.pad });
    }
}

impl Server {
    /// The items of `text`, the answer to LIST of `dir`, "." and ".." left out. The server is asked
    /// where the lines do not tell its spaces from the names': one SIZE or CWD for the folder. If it
    /// does not tell (no SIZE, no permission), they are taken for the server's, as `suppaftp` does;
    /// an error if one item could then be mistaken for another.
    pub(super) async fn read_list(&self, dir: &str, text: &str) -> Result<Vec<Item>, Error> {
        let mut items = listing::read(text, false).0;
        while let Some(d) = doubt(&mut items) {
            let pad = if self.is_there(dir, &d.most, 0).await? {
                0
            } else if !d.mixed || self.is_there(dir, &d.least, d.pad).await? {
                d.pad
            } else {
                log!("ftp: the spaces before the names of {dir:?} not told from the server's: {:?} could be another item's name", named(&d.most, 0));
                return Err((BAD_NAME, named(&d.most, 0)));
            };
            log!("ftp: {dir:?}: {pad} spaces before the names are the server's");
            settle(&mut items, d.column, pad);
        }
        Ok(listing::without_dots(items))
    }

    /// Whether the server finds the item `f` of `dir`, `pad` of its spaces taken for the server's.
    async fn is_there(&self, dir: &str, f: &Item, pad: usize) -> Result<bool, Error> {
        let path = format!("{dir}{}", named(f, pad));
        let mut asked = Err(("", String::new()));
        if f.dir || f.link {
            asked = self.check_dir(&path).await;
        }
        if asked.is_err() && !f.dir {
            asked = self.size(&path).await.map(|_| ());
        }
        match asked {
            Err(e) if e.0 == SILENT => Err(e),
            r => Ok(r.is_ok()),
        }
    }
}
