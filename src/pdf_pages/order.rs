//! The pages of a PDF as they will be in the new file: which ones, in which order, turned how. Without
//! the interface; the file does not change.

/// A page: which one of the file (from 0), and how many quarters clockwise it is turned (0-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub(crate) from: u32,
    pub(crate) turn: u8,
}

/// `chosen` and `before` are places in `sheets`, from 0; those past the end count for nothing.
pub(crate) struct Order {
    /// How many pages the file has.
    pages: u32,
    sheets: Vec<Sheet>,
    /// `sheets` before each change, and after those undone.
    before: Vec<Vec<Sheet>>,
    after: Vec<Vec<Sheet>>,
}

impl Order {
    pub(crate) fn new(pages: u32) -> Self {
        Order { pages, sheets: as_is(pages).collect(), before: Vec::new(), after: Vec::new() }
    }

    pub(crate) fn sheets(&self) -> &[Sheet] {
        &self.sheets
    }

    /// The pages `chosen` turned by `quarters` clockwise.
    pub(crate) fn turn(&mut self, chosen: &[usize], quarters: u8) {
        let mut new = self.sheets.clone();
        for &n in chosen {
            if let Some(s) = new.get_mut(n) {
                s.turn = (s.turn + quarters % 4) % 4;
            }
        }
        self.change(new);
    }

    /// The pages `chosen` out; `false` when none would be left, and nothing changes.
    pub(crate) fn remove(&mut self, chosen: &[usize]) -> bool {
        let (_, rest) = self.split(chosen);
        if rest.is_empty() {
            return false;
        }
        self.change(rest);
        true
    }

    /// The pages `chosen`, together and in the order they are in, before the one now at `before`
    /// (past the last one: at the end).
    pub(crate) fn move_to(&mut self, chosen: &[usize], before: usize) {
        let before = before.min(self.sheets.len());
        let at = before - self.marks(chosen)[..before].iter().filter(|on| **on).count();
        let (moved, mut rest) = self.split(chosen);
        rest.splice(at..at, moved);
        self.change(rest);
    }

    /// Whether there is something to undo, and to do again.
    pub(crate) fn steps(&self) -> (bool, bool) {
        (!self.before.is_empty(), !self.after.is_empty())
    }

    /// `false`: nothing to undo.
    pub(crate) fn undo(&mut self) -> bool {
        let Some(old) = self.before.pop() else { return false };
        self.after.push(std::mem::replace(&mut self.sheets, old));
        true
    }

    /// `false`: nothing to do again.
    pub(crate) fn redo(&mut self) -> bool {
        let Some(new) = self.after.pop() else { return false };
        self.before.push(std::mem::replace(&mut self.sheets, new));
        true
    }

    /// All the pages as they are in the file: one change, to undo as the others.
    pub(crate) fn restore(&mut self) {
        self.change(as_is(self.pages).collect());
    }

    /// Whether the new file would not be as the one there.
    pub(crate) fn changed(&self) -> bool {
        !self.sheets.iter().copied().eq(as_is(self.pages))
    }

    /// The plan of the whole new file, for Save and Save as: as the engine's `rebuild` takes it
    /// ("0-9 12r1 11").
    pub(crate) fn plan(&self) -> String {
        plan(&self.sheets)
    }

    /// The plan of the pages `chosen` alone, turned and in the order they are in here, for Extract.
    pub(crate) fn plan_of(&self, chosen: &[usize]) -> String {
        plan(&self.split(chosen).0)
    }

    /// For each page, whether it is among `chosen`.
    fn marks(&self, chosen: &[usize]) -> Vec<bool> {
        let mut on = vec![false; self.sheets.len()];
        for &n in chosen {
            if let Some(o) = on.get_mut(n) {
                *o = true;
            }
        }
        on
    }

    /// The pages `chosen` and the others, each in their order.
    fn split(&self, chosen: &[usize]) -> (Vec<Sheet>, Vec<Sheet>) {
        let (a, b): (Vec<_>, Vec<_>) = self.sheets.iter().zip(self.marks(chosen)).partition(|(_, on)| *on);
        let sheets = |v: Vec<(&Sheet, bool)>| v.into_iter().map(|(s, _)| *s).collect();
        (sheets(a), sheets(b))
    }

    /// One more change, to undo; one that changes nothing is none.
    fn change(&mut self, new: Vec<Sheet>) {
        if new != self.sheets {
            self.before.push(std::mem::replace(&mut self.sheets, new));
            self.after.clear();
        }
    }
}

/// The pages of a file of `pages` as they are.
fn as_is(pages: u32) -> impl Iterator<Item = Sheet> {
    (0..pages).map(|from| Sheet { from, turn: 0 })
}

fn plan(sheets: &[Sheet]) -> String {
    let runs = sheets.chunk_by(|a, b| a.from + 1 == b.from && a.turn == b.turn);
    let said = runs.map(|r| {
        let (a, b) = (r[0], r[r.len() - 1]);
        let pages = if r.len() == 1 { a.from.to_string() } else { format!("{}-{}", a.from, b.from) };
        if a.turn == 0 { pages } else { format!("{pages}r{}", a.turn) }
    });
    said.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turned_moved_taken_out_and_back() {
        let mut o = Order::new(6);
        assert_eq!((o.plan(), o.changed(), o.undo(), o.redo()), ("0-5".to_string(), false, false, false));
        o.turn(&[1, 2], 3);
        o.turn(&[2], 2);
        assert_eq!(o.plan(), "0 1r3 2r1 3-5");
        // Two apart go together, in their order, before page 1.
        o.move_to(&[5, 3], 0);
        assert_eq!(o.plan(), "3 5 0 1r3 2r1 4");
        o.move_to(&[0], 6);
        assert_eq!(o.plan(), "5 0 1r3 2r1 4 3");
        assert_eq!(o.plan_of(&[3, 0]), "5 2r1");
        assert!(o.remove(&[0, 2]) && !o.remove(&[0, 1, 2, 3]));
        assert_eq!((o.plan(), o.changed()), ("0 2r1 4 3".to_string(), true));
        while o.undo() {}
        assert_eq!((o.plan(), o.changed()), ("0-5".to_string(), false));
        while o.redo() {}
        assert_eq!(o.plan(), "0 2r1 4 3");
        assert_eq!(o.steps(), (true, false));
        // A new change forgets those undone; one of nothing is none.
        o.undo();
        o.turn(&[], 1);
        assert!(o.redo() && o.undo());
        o.turn(&[0], 1);
        assert!(!o.redo());
    }

    /// Restored after pages turned, moved and taken out it is as at the start, in one step: Undo
    /// goes back to before it, Redo does it again. With nothing changed it is no step.
    #[test]
    fn restored_in_one_step() {
        let mut o = Order::new(5);
        o.restore();
        assert_eq!((o.changed(), o.steps()), (false, (false, false)), "nothing to restore");
        o.turn(&[1], 1);
        o.move_to(&[4], 0);
        assert!(o.remove(&[1, 3]));
        assert_eq!(o.plan(), "4 1r1 3");
        o.restore();
        assert_eq!((o.plan(), o.changed(), o.steps()), ("0-4".to_string(), false, (true, false)));
        assert!(o.undo());
        assert_eq!((o.plan(), o.changed(), o.steps()), ("4 1r1 3".to_string(), true, (true, true)));
        assert!(o.redo());
        assert_eq!((o.plan(), o.changed(), o.steps()), ("0-4".to_string(), false, (true, false)));
        // Again: nothing to restore, and what was done stays to be undone.
        o.restore();
        assert!(o.undo() && o.plan() == "4 1r1 3");
        // Those undone are forgotten, as after any change.
        o.undo();
        o.restore();
        assert_eq!((o.plan(), o.steps().1), ("0-4".to_string(), false));
    }

    /// Places past the end count for nothing; four quarters are none; the last page stays.
    #[test]
    fn the_edges_of_the_order() {
        let mut o = Order::new(3);
        o.turn(&[1, 7], 1);
        o.turn(&[1], 3);
        assert_eq!((o.plan(), o.changed()), ("0-2".to_string(), false), "four quarters");
        o.move_to(&[9], 0);
        o.move_to(&[0, 1, 2], 1);
        assert_eq!(o.plan(), "0-2", "all of them moved among themselves");
        assert!(!o.remove(&[0, 1, 2]) && o.remove(&[0, 1]));
        assert!(!o.remove(&[0]) && !Order::new(1).remove(&[0]));
        // Moved back by hand it is as it was: nothing to save.
        let mut o = Order::new(3);
        o.move_to(&[0], 3);
        assert_eq!((o.plan(), o.changed()), ("1-2 0".to_string(), true));
        o.move_to(&[2], 0);
        assert!(!o.changed() && o.steps() == (true, false));
        // Of the pages taken out nothing is in the plan of Extract either.
        assert!(o.remove(&[1]));
        assert_eq!((o.plan_of(&[0, 1]), o.plan_of(&[1])), ("0 2".to_string(), "2".to_string()));
    }
}
