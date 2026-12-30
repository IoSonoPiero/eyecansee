//! The layers of a PDF in the viewer (PDF38), without the interface: what the engine says of them
//! (engine 1.3, `layers`, read here), which are on as chosen in the panel, a group's layers one at
//! a time, and the layers to hide when the pages are drawn (`render … hide`). With an engine before
//! 1.3, a file that seems to have layers (`marked`) is said to need the new engine. The panel is
//! `pdf_layers_view.rs`; the engine's side `pdf-engine/src/layers.rs`.

use std::io::{BufRead, Read};
use std::path::Path;

/// What the panel says when the engine is older than 1.3.
pub(crate) const OLD: &str = "pdf-layers-old";

/// The most rows read from the engine (its `layers::MAX_ROWS`).
const MAX_ROWS: usize = 2000;
/// The deepest row (the engine's `layers::MAX_DEPTH`): each step is a wider one in the panel.
const MAX_DEPTH: u32 = 32;
/// The longest name kept, in characters, and the most layers in all the groups together (N09.1,
/// audit 30/12).
const MAX_NAME: usize = 200;
const MAX_GROUPED: usize = 100_000;

/// A row of the panel: a layer, or a title above some.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layer {
    pub(crate) depth: u32,
    /// Its place in the file's list of layers, what the engine hides; `None` for a title.
    pub(crate) ocg: Option<u32>,
    pub(crate) on: bool,
    pub(crate) locked: bool,
    pub(crate) name: String,
}

/// The layers of a PDF, as chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Layers {
    pub(crate) rows: Vec<Layer>,
    /// Layers of which one at a time is on.
    pub(crate) groups: Vec<Vec<u32>>,
    /// The engine can draw it with layers of the user's choice.
    pub(crate) changeable: bool,
    /// Something was changed: the pages are drawn with `hidden`.
    pub(crate) changed: bool,
}

/// What the viewer knows of the layers of a PDF that has them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Known {
    Some(Layers),
    /// The engine is older than 1.3, and the file seems to have layers.
    OldEngine,
}

impl Layers {
    /// Layer `ocg` turned on or off, by the user: in a group, the others off when it goes on. A
    /// locked one, or a file that cannot be changed, stays as it is.
    pub(crate) fn set(&mut self, ocg: u32, on: bool) {
        let Some(i) = self.rows.iter().position(|r| r.ocg == Some(ocg)) else { return };
        if !self.changeable || self.rows[i].locked || self.rows[i].on == on {
            return;
        }
        let others: Vec<u32> = if on { self.groups.iter().filter(|g| g.contains(&ocg)).flatten().copied().filter(|o| *o != ocg).collect() } else { Vec::new() };
        for r in &mut self.rows {
            if r.ocg == Some(ocg) {
                r.on = on;
            } else if r.ocg.is_some_and(|o| others.contains(&o)) && !r.locked {
                r.on = false;
            }
        }
        self.changed = true;
    }

    /// All the layers on, or all off (the locked ones stay).
    pub(crate) fn all(&mut self, on: bool) {
        let ocgs: Vec<u32> = self.rows.iter().filter_map(|r| r.ocg).collect();
        for ocg in ocgs {
            self.set(ocg, on);
        }
    }

    /// The layers to hide when drawing, `None` while nothing was changed (the file as it is).
    pub(crate) fn hidden(&self) -> Option<Vec<u32>> {
        self.changed.then(|| self.rows.iter().filter(|r| !r.on).filter_map(|r| r.ocg).collect())
    }
}

/// The answer `layers <rows> <groups> <changeable>` whose first line goes on with `rest`, and its
/// lines (`pdf-engine/src/protocol.rs`).
pub(crate) fn answer(rest: &str, output: &mut impl BufRead) -> Result<Layers, String> {
    let bad = || format!("bad layers answer {rest:?}");
    let w: Vec<usize> = rest.split(' ').map(|w| w.parse().map_err(|_| bad())).collect::<Result<_, _>>()?;
    let [rows, groups, changeable] = w[..] else { return Err(bad()) };
    if rows > MAX_ROWS || groups > MAX_ROWS || changeable > 1 {
        return Err(bad());
    }
    let mut line = String::new();
    let mut next = |line: &mut String| {
        line.clear();
        match crate::pdf_engine::read_line(output, line) {
            Ok(0) => Err("layers answer cut short".to_string()),
            Err(e) => Err(e.to_string()),
            Ok(_) => Ok(()),
        }
    };
    let mut l = Layers { changeable: changeable == 1, ..Layers::default() };
    for _ in 0..rows {
        next(&mut line)?;
        let mut w = line.trim_end_matches('\n').splitn(5, ' ');
        let mut word = || w.next().ok_or_else(|| format!("bad layer {line:?}"));
        let depth = word()?.parse().ok().filter(|d| *d <= MAX_DEPTH).ok_or_else(bad)?;
        let ocg = match word()? {
            "-" => None,
            n => Some(n.parse().map_err(|_| bad())?),
        };
        let (on, locked) = (word()? == "1", word()? == "1");
        let name = word().unwrap_or_default();
        let name = if name.chars().nth(MAX_NAME).is_none() { name.to_string() } else { name.chars().take(MAX_NAME - 1).chain(['…']).collect() };
        l.rows.push(Layer { depth, ocg, on, locked, name });
    }
    let mut grouped = 0;
    for _ in 0..groups {
        next(&mut line)?;
        let g = line.trim_end_matches('\n');
        let g: Vec<u32> = if g.is_empty() { Vec::new() } else { g.split(' ').map(|n| n.parse().map_err(|_| bad())).collect::<Result<_, _>>()? };
        grouped += g.len();
        if grouped > MAX_GROUPED {
            return Err(format!("more than {MAX_GROUPED} layers in the groups"));
        }
        l.groups.push(g);
    }
    Ok(l)
}

/// The file at `path` seems to have layers: `/OCProperties` in its bytes (not when its catalog is
/// compressed in an object stream), for an engine before 1.3 that cannot say.
pub(crate) fn marked(path: &Path) -> bool {
    const MARK: &[u8] = b"/OCProperties";
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut buf = vec![0; 1 << 20];
    let mut kept = 0;
    loop {
        let Ok(n) = f.read(&mut buf[kept..]) else { return false };
        if n == 0 {
            return false;
        }
        let end = kept + n;
        if buf[..end].windows(MARK.len()).any(|w| w == MARK) {
            return true;
        }
        // The end kept, a mark cut in two found with the next bytes.
        let keep = (MARK.len() - 1).min(end);
        buf.copy_within(end - keep..end, 0);
        kept = keep;
    }
}

/// Layers for the tests: a title, a locked layer, a group.
/// The layers `read` of a file as chosen before (`chosen`, kept while EyeCanSee stays open) when
/// the file still has the same layers: the same rows but whether they are on, the same groups, and
/// changeable the same (V15.1, audit 15/12: another file put in its place with as many layers
/// showed the names and choices of the one before, and the engine hid its layers by their numbers).
pub(crate) fn as_chosen(read: Layers, chosen: Option<&Layers>) -> Layers {
    let row = |l: &Layer| (l.depth, l.ocg, l.locked, l.name.clone());
    let same = |c: &Layers| c.groups == read.groups && c.changeable == read.changeable && c.rows.iter().map(row).eq(read.rows.iter().map(row));
    match chosen {
        Some(c) if same(c) => c.clone(),
        _ => read,
    }
}

#[cfg(test)]
pub(crate) fn sample() -> Layers {
    let row = |depth, ocg, on, locked, name: &str| Layer { depth, ocg, on, locked, name: name.into() };
    Layers {
        rows: vec![row(0, Some(0), true, false, "Base"), row(1, Some(1), false, false, "È o"), row(0, None, false, false, "Group"), row(1, Some(2), false, true, "Print"), row(1, Some(3), true, false, "Notes")],
        groups: vec![vec![1, 3]],
        changeable: true,
        changed: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_s_answer_is_read() {
        let mut out: &[u8] = b"0 0 1 0 Base\n1 - 0 0 Title with  spaces\n0 3 1 1 \n1 2\n\n";
        let l = answer("3 2 1", &mut out).unwrap();
        assert_eq!(l.rows[0], Layer { depth: 0, ocg: Some(0), on: true, locked: false, name: "Base".into() });
        assert_eq!((l.rows[1].ocg, l.rows[1].name.as_str()), (None, "Title with  spaces"));
        assert_eq!((l.rows[2].on, l.rows[2].locked, l.rows[2].name.as_str()), (true, true, ""));
        assert_eq!(l.groups, [vec![1, 2], vec![]]);
        assert!(l.changeable && !l.changed && l.hidden().is_none());
        for (rest, lines) in [("1 0 1", &b""[..]), ("1 0 2", b"0 0 1 0 a\n"), ("x 0 1", b""), ("1 0", b""), ("1 0 1", b"0 x 1 0 a\n"), ("0 1 0", b"1 x\n"), ("9999 0 0", b"")] {
            assert!(answer(rest, &mut &lines[..]).is_err(), "{rest} {lines:?}");
        }
    }

    /// N09.1 (audit 30/12): the names, made up here, are cut, a row is at most 32 steps in, and the
    /// groups have a ceiling on the whole: a file made on purpose had them all in the memory, copied
    /// at every frame.
    #[test]
    fn what_the_layers_hold_has_a_ceiling() {
        let read = |rest: &str, lines: &str| answer(rest, &mut lines.as_bytes());
        let name = |n: usize| read("1 0 1", &format!("0 0 1 0 {}\n", "è".repeat(n))).unwrap().rows.remove(0).name;
        assert_eq!(name(200), "è".repeat(200));
        assert_eq!(name(201), format!("{}…", "è".repeat(199)));
        assert_eq!(name(100_000).chars().count(), 200);
        assert!(name(100_000).capacity() < 2000, "the room of the whole name kept");
        assert_eq!(read("1 0 1", "32 0 1 0 a\n").unwrap().rows[0].depth, 32);
        assert!(read("1 0 1", "33 0 1 0 a\n").is_err() && read("1 0 1", "4000000000 0 1 0 a\n").is_err());
        let group = |n: usize| read("0 2 1", &format!("{}\n", vec!["1"; n / 2].join(" ")).repeat(2));
        assert!(group(100_000).is_ok() && group(100_002).is_err());
    }

    #[test]
    fn layers_turned_on_and_off() {
        let mut l = sample();
        l.set(0, false);
        assert_eq!(l.hidden(), Some(vec![0, 1, 2]));
        // On in a group: the other of the group off.
        l.set(1, true);
        assert_eq!(l.hidden(), Some(vec![0, 2, 3]));
        // Locked: stays off.
        l.set(2, true);
        assert_eq!(l.hidden(), Some(vec![0, 2, 3]));
        l.all(true);
        // A group keeps one on: the last turned on.
        assert_eq!(l.hidden(), Some(vec![1, 2]));
        l.all(false);
        assert_eq!(l.hidden(), Some(vec![0, 1, 2, 3]));
        // A file that cannot be changed stays as it is.
        let mut fixed = Layers { changeable: false, ..sample() };
        fixed.set(0, false);
        assert_eq!(fixed, Layers { changeable: false, ..sample() });
    }

    /// V15.1 (audit 15/12): the layers chosen come back on a file read again only when it has the
    /// same layers: the same rows but whether they are on, the same groups, changeable the same.
    /// Another file put in its place with as many layers (other names, other numbers, a lock, a
    /// group) shows its own, not the names and choices of the one before.
    #[test]
    fn a_choice_comes_back_only_on_the_same_layers() {
        let mut chosen = sample();
        chosen.set(0, false);
        assert_eq!(as_chosen(sample(), Some(&chosen)), chosen, "the same file");
        assert_eq!(as_chosen(sample(), None), sample());
        let others: [fn(&mut Layers); 6] = [
            |l| l.rows[0].name = "Other".into(),
            |l| l.rows[1].ocg = Some(4),
            |l| l.rows[3].locked = false,
            |l| l.rows[4].depth = 0,
            |l| l.groups = vec![],
            |l| l.changeable = false,
        ];
        for (i, change) in others.into_iter().enumerate() {
            let mut read = sample();
            change(&mut read);
            assert_eq!(as_chosen(read.clone(), Some(&chosen)), read, "change {i}: the choice of the file before");
        }
    }

    #[test]
    fn a_file_with_layers_seen_without_the_engine() {
        let dir = std::env::temp_dir().join(format!("ecs-pdf-layers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let with = dir.join("with.pdf");
        // Across the first megabyte's end.
        let mut bytes = vec![b' '; (1 << 20) - 5];
        bytes.extend_from_slice(b"/OCProperties << >>");
        std::fs::write(&with, &bytes).unwrap();
        let without = dir.join("without.pdf");
        std::fs::write(&without, b"%PDF-1.4 /OCPropertie").unwrap();
        assert!(marked(&with) && !marked(&without) && !marked(&dir.join("missing.pdf")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
