//! The course of a drag on X11 (#448) without the X server: which window under the pointer takes
//! it, what is sent to it and when (the XDND protocol, version 5), what the drag inside is told.
//! `x11.rs` looks at the server, gives it here, and sends what comes out.

use std::time::{Duration, Instant};

use super::super::Back;

/// The version of the protocol spoken here, and the oldest a window may speak: before it there
/// were no actions as they are now, and GTK and Qt leave those windows out too.
const VERSION: u32 = 5;
const OLDEST: u32 = 3;

/// How long a program may take to say whether it takes the files: over it with the button held,
/// then it is asked again; let go, then the drag is given up.
const STATUS_WAIT: Duration = Duration::from_secs(5);

/// A program that says no is asked again this often: Nemo says no at first, while it reads the
/// list to know what comes, and says yes only to the next position (22/12).
const ASK_AGAIN: Duration = Duration::from_millis(50);

/// How long a program that says no is still asked, once the button is let go.
const LAST_ASKS: Duration = Duration::from_millis(500);

/// How long the list stays ready for a program the files were let go over, if it never says it is
/// done: it may first ask what to do with them, in a menu.
const FINISH_WAIT: Duration = Duration::from_secs(60);

/// Windows inside windows looked at, at most: a tree that changes while read has no end.
const DEPTH: usize = 32;

/// A window that takes drags: its number, where its messages go (another window, if it named one
/// with `XdndProxy`), and the version spoken with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Target {
    pub(super) window: u32,
    pub(super) to: u32,
    pub(super) version: u32,
}

/// What is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Under {
    /// Nothing that takes drags.
    Nothing,
    /// EyeCanSee's window, at this position of it (its pixels).
    Ours(i16, i16),
    Theirs(Target),
}

/// What the server says of a window.
pub(super) trait Windows {
    /// The window inside `window` that the pointer is over (0: none), and where the pointer is in
    /// `window`. `None`: the window is gone.
    fn look(&self, window: u32) -> Option<(u32, i16, i16)>;
    /// Its `XdndAware`, the newest version it speaks.
    fn aware(&self, window: u32) -> Option<u32>;
    /// Its `XdndProxy`.
    fn proxy(&self, window: u32) -> Option<u32>;
}

/// Who takes a drag over `window`: itself or its proxy, which must name itself as one (a property
/// left behind by a program that is gone does not count).
fn target(windows: &impl Windows, window: u32) -> Option<Target> {
    let to = windows.proxy(window).filter(|&p| windows.proxy(p) == Some(p)).unwrap_or(window);
    let version = windows.aware(to).filter(|&v| v >= OLDEST)?.min(VERSION);
    Some(Target { window, to, version })
}

/// What is under the pointer, from `child` of the `root` window down: the first window that takes
/// drags, or ours. The desktop may take them for the root window, looked at last.
pub(super) fn under(windows: &impl Windows, root: u32, child: u32, ours: u32) -> Under {
    let mut window = child;
    for _ in 0..DEPTH {
        if window == 0 {
            break;
        }
        if window != ours
            && let Some(t) = target(windows, window)
        {
            return Under::Theirs(t);
        }
        let Some((inside, x, y)) = windows.look(window) else { return Under::Nothing };
        if window == ours {
            return Under::Ours(x, y);
        }
        window = inside;
    }
    target(windows, root).map_or(Under::Nothing, Under::Theirs)
}

/// What is to be done after a look at the pointer, or a message.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Do {
    Enter(Target),
    /// The pointer at this position of the screen.
    Position(Target, (i16, i16)),
    Leave(Target),
    Drop(Target),
    Tell(Back),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// The button held.
    Held,
    /// Let go over a program that has not said yet whether it takes the files at that point.
    LetGo(Instant),
    /// Given to the program, which reads the list.
    Dropped(Instant),
    /// Over, and how, for the log.
    Over(&'static str),
}

/// A drag under way.
pub(super) struct Course {
    /// Pixels of the window for one of its logical pixels.
    scale: f32,
    phase: Phase,
    over: Under,
    /// Where the pointer is on the screen, and the last position sent to the program under it.
    at: (i16, i16),
    sent: Option<(i16, i16)>,
    /// Since when that position waits for an answer: one at a time.
    asked: Option<Instant>,
    /// The program under the pointer takes the files.
    takes: bool,
    /// When it last said that it does not.
    refused: Option<Instant>,
    todo: Vec<Do>,
}

impl Course {
    pub(super) fn new(scale: f32) -> Course {
        Course { scale, phase: Phase::Held, over: Under::Nothing, at: (0, 0), sent: None, asked: None, takes: false, refused: None, todo: vec![Do::Tell(Back::Takes(false))] }
    }

    /// The button is still held, as far as known: the pointer is to be looked at.
    pub(super) fn held(&self) -> bool {
        self.phase == Phase::Held
    }

    /// How it went, once it is over.
    pub(super) fn over(&self) -> Option<&'static str> {
        if let Phase::Over(how) = self.phase { Some(how) } else { None }
    }

    pub(super) fn todo(&mut self) -> Vec<Do> {
        std::mem::take(&mut self.todo)
    }

    /// The pointer as it is now: at `at` of the screen, over `under`, the button held or not.
    pub(super) fn see(&mut self, under: Under, at: (i16, i16), held: bool, now: Instant) {
        if self.phase != Phase::Held {
            return;
        }
        self.at = at;
        self.move_to(under);
        if !held {
            match self.over {
                Under::Ours(..) => self.end("let go over the window", Some(Back::Dropped)),
                Under::Nothing => self.end("let go where nothing takes it", Some(Back::Ended)),
                // The drag inside is over; what the program answers changes nothing there.
                Under::Theirs(_) => {
                    self.todo.push(Do::Tell(Back::Ended));
                    self.phase = Phase::LetGo(now);
                }
            }
        }
        self.go_on(now);
    }

    /// The program over which the pointer is answered (`XdndStatus`).
    pub(super) fn status(&mut self, window: u32, takes: bool, now: Instant) {
        if !self.is_target(window) || !matches!(self.phase, Phase::Held | Phase::LetGo(_)) {
            return;
        }
        self.asked = None;
        self.refused = (!takes).then_some(now);
        self.taking(takes);
        self.go_on(now);
    }

    /// The program is done with the files (`XdndFinished`).
    pub(super) fn finished(&mut self, window: u32) {
        if matches!(self.phase, Phase::Dropped(_)) && self.is_target(window) {
            self.end("let go in another program", None);
        }
    }

    /// Given up (Esc), or taken away by another drag: `Back::Ended` if the drag inside does not
    /// know. Once the files are let go nothing changes: the program is reading them.
    pub(super) fn cancel(&mut self, tell: bool) {
        if self.phase == Phase::Held {
            self.leave();
            self.end("cancelled", tell.then_some(Back::Ended));
        }
    }

    /// Another program has the selection of the drags now: the list can no longer be given.
    pub(super) fn lost(&mut self) {
        self.cancel(true);
        if self.over().is_none() {
            self.leave();
            self.end("another drag began before this one was read", None);
        }
    }

    /// The time passed: a program that does not answer is not waited for ever.
    pub(super) fn tick(&mut self, now: Instant) {
        match self.phase {
            Phase::LetGo(since) if now - since >= STATUS_WAIT => {
                self.leave();
                self.end("the other program did not answer", None);
            }
            Phase::Dropped(since) if now - since >= FINISH_WAIT => self.end("let go in another program, which did not say it was done", None),
            Phase::LetGo(_) => self.go_on(now),
            _ => {}
        }
    }

    fn is_target(&self, window: u32) -> bool {
        matches!(self.over, Under::Theirs(t) if t.window == window || t.to == window)
    }

    fn end(&mut self, how: &'static str, tell: Option<Back>) {
        self.todo.extend(tell.map(Do::Tell));
        self.phase = Phase::Over(how);
    }

    fn taking(&mut self, takes: bool) {
        if self.takes != takes {
            self.takes = takes;
            self.todo.push(Do::Tell(Back::Takes(takes)));
        }
    }

    fn leave(&mut self) {
        // A program the files were given to reads them: nothing to leave.
        if let Under::Theirs(t) = self.over
            && !matches!(self.phase, Phase::Dropped(_))
        {
            self.todo.push(Do::Leave(t));
        }
    }

    fn move_to(&mut self, under: Under) {
        if self.over == under {
            return;
        }
        let moved_inside = matches!((self.over, under), (Under::Ours(..), Under::Ours(..)));
        if !moved_inside {
            if matches!(self.over, Under::Ours(..)) {
                self.todo.push(Do::Tell(Back::Left));
            }
            self.leave();
            (self.sent, self.asked, self.refused) = (None, None, None);
            self.taking(false);
        }
        self.over = under;
        match under {
            Under::Ours(x, y) => self.todo.push(Do::Tell(Back::Over(f32::from(x) / self.scale, f32::from(y) / self.scale))),
            Under::Theirs(t) => self.todo.push(Do::Enter(t)),
            Under::Nothing => {}
        }
    }

    /// Over a program that has answered: told where the pointer is, if it moved since or if it said
    /// no a while ago; there, the button let go, the files are given or not.
    fn go_on(&mut self, now: Instant) {
        let Under::Theirs(t) = self.over else { return };
        let let_go = match self.phase {
            Phase::Held => None,
            Phase::LetGo(since) => Some(since),
            _ => return,
        };
        // An answer that never comes: asked again while held; let go, `tick` gives up.
        if self.asked.is_some_and(|since| let_go.is_some() || now - since < STATUS_WAIT) {
            return;
        }
        let given_up = let_go.is_some_and(|since| now - since >= LAST_ASKS);
        let again = !given_up && self.refused.is_some_and(|since| now - since >= ASK_AGAIN);
        if self.sent != Some(self.at) || again {
            (self.sent, self.asked) = (Some(self.at), Some(now));
            self.todo.push(Do::Position(t, self.at));
        } else if let_go.is_some() && self.takes {
            self.todo.push(Do::Drop(t));
            self.phase = Phase::Dropped(now);
        } else if given_up {
            self.leave();
            self.end("not taken by the program under the pointer", None);
        }
    }
}

/// The numbers of an `XdndEnter`: the window of the drag, the version, one type offered.
pub(super) fn enter(source: u32, t: Target, list_type: u32) -> [u32; 5] {
    [source, t.version << 24, list_type, 0, 0]
}

/// Of an `XdndPosition`: where on the screen, the time, the action (a copy).
pub(super) fn position(source: u32, at: (i16, i16), time: u32, copy: u32) -> [u32; 5] {
    let word = |v: i16| u32::from(v.cast_unsigned());
    [source, 0, word(at.0) << 16 | word(at.1), time, copy]
}

/// Whether an `XdndStatus` takes the files: it says so, and it does not want to move them (only
/// a copy is offered, and the originals stay).
pub(super) fn takes(status: &[u32; 5], move_action: u32) -> bool {
    status[1] & 1 == 1 && status[4] != move_action
}

/// What a program that asks for the selection of the drag gets.
#[derive(Debug, PartialEq)]
pub(super) enum Answer {
    /// The formats there are.
    Formats,
    /// When the selection was taken.
    Time,
    List,
    No,
}

/// The formats a program may ask for, as numbers of this server.
pub(super) struct Formats {
    pub(super) targets: u32,
    pub(super) timestamp: u32,
    pub(super) list: u32,
}

pub(super) fn answer(asked: u32, f: &Formats) -> Answer {
    match asked {
        a if a == f.list => Answer::List,
        a if a == f.targets => Answer::Formats,
        a if a == f.timestamp => Answer::Time,
        _ => Answer::No,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    use super::{ASK_AGAIN, Answer, Course, Do, FINISH_WAIT, Formats, LAST_ASKS, STATUS_WAIT, Target, Under, Windows, answer, enter, position, takes, under};
    use crate::drag_out::Back;

    const ROOT: u32 = 1;
    const OURS: u32 = 20;

    /// Windows made up: what is inside each under the pointer, versions and proxies.
    #[derive(Default)]
    struct Fake {
        inside: HashMap<u32, (u32, i16, i16)>,
        aware: HashMap<u32, u32>,
        proxy: HashMap<u32, u32>,
    }

    impl Windows for Fake {
        fn look(&self, w: u32) -> Option<(u32, i16, i16)> {
            self.inside.get(&w).copied()
        }
        fn aware(&self, w: u32) -> Option<u32> {
            self.aware.get(&w).copied()
        }
        fn proxy(&self, w: u32) -> Option<u32> {
            self.proxy.get(&w).copied()
        }
    }

    fn theirs(window: u32) -> Target {
        Target { window, to: window, version: 5 }
    }

    /// #448: the window that takes the drag is inside the frame the window manager draws; the
    /// version is the older of the two; a window too old, or gone, takes nothing.
    #[test]
    fn the_window_under_the_pointer() {
        let mut w = Fake::default();
        w.inside.extend([(10, (11, 5, 30)), (11, (12, 5, 5)), (12, (0, 1, 1))]);
        assert_eq!(under(&w, ROOT, 0, OURS), Under::Nothing, "the empty screen");
        assert_eq!(under(&w, ROOT, 10, OURS), Under::Nothing, "a program without drags");
        w.aware.insert(11, 4);
        assert_eq!(under(&w, ROOT, 10, OURS), Under::Theirs(Target { version: 4, ..theirs(11) }));
        w.aware.insert(11, 7);
        assert_eq!(under(&w, ROOT, 10, OURS), Under::Theirs(theirs(11)));
        w.aware.insert(11, 2);
        assert_eq!(under(&w, ROOT, 10, OURS), Under::Nothing, "version 2");
        assert_eq!(under(&w, ROOT, 99, OURS), Under::Nothing, "a window gone");
        // Ours, which winit says takes drags too: never as another program's.
        w.inside.extend([(19, (OURS, 1, 1)), (OURS, (0, 640, 400))]);
        w.aware.insert(OURS, 5);
        assert_eq!(under(&w, ROOT, 19, OURS), Under::Ours(640, 400));
        // Its frame, outside its content.
        w.inside.insert(19, (0, 300, 4));
        assert_eq!(under(&w, ROOT, 19, OURS), Under::Nothing);
        // Windows inside windows without end.
        w.inside.extend([(30, (31, 0, 0)), (31, (30, 0, 0))]);
        assert_eq!(under(&w, ROOT, 30, OURS), Under::Nothing);
    }

    /// #448: messages go to the proxy a window names, if the proxy names itself; the desktop's
    /// for the root window, only where no other window takes the drag.
    #[test]
    fn a_window_that_names_another() {
        let mut w = Fake::default();
        w.inside.insert(10, (0, 1, 1));
        w.aware.extend([(10, 5), (50, 5)]);
        w.proxy.insert(10, 50);
        assert_eq!(under(&w, ROOT, 10, OURS), Under::Theirs(theirs(10)), "a proxy left behind");
        w.proxy.insert(50, 50);
        assert_eq!(under(&w, ROOT, 10, OURS), Under::Theirs(Target { to: 50, ..theirs(10) }));
        w.proxy.insert(ROOT, 50);
        assert_eq!(under(&w, ROOT, 0, OURS), Under::Theirs(Target { to: 50, ..theirs(ROOT) }));
        assert_eq!(under(&w, ROOT, 10, OURS), Under::Theirs(Target { to: 50, ..theirs(10) }));
    }

    /// #448: over another program and let go there: a position at a time, the next one only after
    /// the answer; the files given only once it took them at the last position; then its end.
    #[test]
    fn let_go_over_another_program() {
        let (t, now) = (theirs(11), Instant::now());
        let mut c = Course::new(1.0);
        c.see(Under::Theirs(t), (100, 100), true, now);
        assert_eq!(c.todo(), [Do::Tell(Back::Takes(false)), Do::Enter(t), Do::Position(t, (100, 100))]);
        c.see(Under::Theirs(t), (110, 100), true, now);
        assert_eq!(c.todo(), [], "a second position before the answer");
        c.status(77, true, now);
        assert_eq!(c.todo(), [], "the answer of another window");
        c.status(11, true, now);
        assert_eq!(c.todo(), [Do::Tell(Back::Takes(true)), Do::Position(t, (110, 100))]);
        // Let go elsewhere of the same window, before the answer.
        c.see(Under::Theirs(t), (120, 100), false, now);
        assert_eq!(c.todo(), [Do::Tell(Back::Ended)], "the drag inside is over at once");
        assert!(!c.held());
        c.status(11, true, now);
        assert_eq!(c.todo(), [Do::Position(t, (120, 100))]);
        c.status(11, true, now);
        assert_eq!(c.todo(), [Do::Drop(t)]);
        // Esc, or another drag of ours, does not take back what was given.
        c.cancel(false);
        assert!(c.over().is_none());
        c.finished(77);
        assert!(c.over().is_none());
        c.finished(11);
        assert!(c.over().is_some());
        assert_eq!(c.todo(), []);
    }

    /// #448: refused at the point where it is let go, or over nothing: nothing is given.
    #[test]
    fn let_go_where_it_is_not_taken() {
        let (t, now) = (theirs(11), Instant::now());
        let mut c = Course::new(1.0);
        c.see(Under::Theirs(t), (5, 5), true, now);
        c.status(11, true, now);
        c.see(Under::Theirs(t), (9, 9), false, now);
        c.todo();
        c.status(11, false, now);
        assert_eq!(c.todo(), [Do::Tell(Back::Takes(false))]);
        // Asked for a while more, always the same answer.
        let mut at = now;
        while c.over().is_none() && at < now + STATUS_WAIT {
            at += ASK_AGAIN;
            c.tick(at);
            c.status(11, false, at);
        }
        assert_eq!(at, now + LAST_ASKS);
        assert_eq!(c.todo().last(), Some(&Do::Leave(t)));
        let mut c = Course::new(1.0);
        c.todo();
        c.see(Under::Nothing, (5, 5), false, now);
        assert_eq!(c.todo(), [Do::Tell(Back::Ended)]);
        assert!(c.over().is_some());
    }

    /// #448, Nemo in Linux Mint: brought over it and let go at once, it says no while it reads the
    /// list, then yes at the same place; the files were not given. The same with the button held
    /// and the pointer still.
    #[test]
    fn no_at_first_then_yes() {
        let (t, now) = (theirs(11), Instant::now());
        for held in [true, false] {
            let mut c = Course::new(1.0);
            c.see(Under::Theirs(t), (5, 5), held, now);
            c.status(11, false, now);
            c.todo();
            let later = now + ASK_AGAIN;
            c.see(Under::Theirs(t), (5, 5), held, later);
            c.tick(later);
            assert_eq!(c.todo(), [Do::Position(t, (5, 5))], "not asked again, held {held}");
            c.status(11, true, later);
            let given = if held { vec![Do::Tell(Back::Takes(true))] } else { vec![Do::Tell(Back::Takes(true)), Do::Drop(t)] };
            assert_eq!(c.todo(), given);
        }
    }

    /// #448: from a program to another, and given up there: each is told that the drag left.
    #[test]
    fn from_a_program_to_another() {
        let (a, b, now) = (theirs(11), theirs(12), Instant::now());
        let mut c = Course::new(1.0);
        c.see(Under::Theirs(a), (5, 5), true, now);
        c.status(11, true, now);
        c.todo();
        c.see(Under::Theirs(b), (5, 50), true, now);
        assert_eq!(c.todo(), [Do::Leave(a), Do::Tell(Back::Takes(false)), Do::Enter(b), Do::Position(b, (5, 50))]);
        c.status(11, true, now);
        assert_eq!(c.todo(), [], "an answer of the program left");
        c.cancel(false);
        assert_eq!(c.todo(), [Do::Leave(b)]);
        assert!(c.over().is_some());
    }

    /// #448: back over the window, in its logical pixels also where the desktop is scaled; out
    /// again; back and let go.
    #[test]
    fn back_over_our_window() {
        let now = Instant::now();
        let mut c = Course::new(1.5);
        c.todo();
        c.see(Under::Ours(300, 150), (900, 700), true, now);
        assert_eq!(c.todo(), [Do::Tell(Back::Over(200.0, 100.0))]);
        c.see(Under::Ours(300, 150), (900, 700), true, now);
        assert_eq!(c.todo(), [], "still there");
        c.see(Under::Ours(330, 150), (930, 700), true, now);
        assert_eq!(c.todo(), [Do::Tell(Back::Over(220.0, 100.0))]);
        c.see(Under::Nothing, (5, 5), true, now);
        assert_eq!(c.todo(), [Do::Tell(Back::Left)]);
        c.see(Under::Ours(15, 15), (615, 565), false, now);
        assert_eq!(c.todo(), [Do::Tell(Back::Over(10.0, 10.0)), Do::Tell(Back::Dropped)]);
        assert!(c.over().is_some());
    }

    /// #448: a program that does not answer is asked again while over it; once the button is let
    /// go it is left after a while, and so is one that never says it is done.
    #[test]
    fn a_program_that_does_not_answer() {
        let (t, now) = (theirs(11), Instant::now());
        let mut c = Course::new(1.0);
        c.see(Under::Theirs(t), (5, 5), true, now);
        c.todo();
        let later = now + STATUS_WAIT;
        c.see(Under::Theirs(t), (6, 6), true, later);
        assert_eq!(c.todo(), [Do::Position(t, (6, 6))]);
        c.see(Under::Theirs(t), (6, 6), false, later);
        c.todo();
        c.tick(later + STATUS_WAIT - Duration::from_millis(1));
        assert!(c.over().is_none());
        c.tick(later + STATUS_WAIT);
        assert_eq!(c.todo(), [Do::Leave(t)]);
        assert!(c.over().is_some());
        // Given, never done.
        let mut c = Course::new(1.0);
        c.see(Under::Theirs(t), (5, 5), true, now);
        c.status(11, true, now);
        c.see(Under::Theirs(t), (5, 5), false, now);
        assert_eq!(c.todo().last(), Some(&Do::Drop(t)));
        c.tick(now + FINISH_WAIT);
        assert!(c.over().is_some());
        assert_eq!(c.todo(), []);
    }

    /// #448: the selection taken by another program: before the drop the drag is over, after it
    /// the list can no longer be given.
    #[test]
    fn another_drag_takes_over() {
        let (t, now) = (theirs(11), Instant::now());
        let mut c = Course::new(1.0);
        c.see(Under::Theirs(t), (5, 5), true, now);
        c.todo();
        c.lost();
        assert_eq!(c.todo(), [Do::Leave(t), Do::Tell(Back::Ended)]);
        assert!(c.over().is_some());
        let mut c = Course::new(1.0);
        c.see(Under::Theirs(t), (5, 5), true, now);
        c.status(11, true, now);
        c.see(Under::Theirs(t), (5, 5), false, now);
        c.todo();
        c.lost();
        assert_eq!(c.todo(), []);
        assert!(c.over().is_some());
    }

    /// #448: the numbers of the messages, as the protocol lays them out; a position left of or
    /// above the first screen keeps its 16 bits.
    #[test]
    fn the_messages() {
        assert_eq!(enter(7, theirs(11), 300), [7, 5 << 24, 300, 0, 0]);
        assert_eq!(position(7, (0x0102, 0x0304), 9, 400), [7, 0, 0x0102_0304, 9, 400]);
        assert_eq!(position(7, (-1, -2), 9, 400)[2], 0xFFFF_FFFE);
        let (copy, moved) = (400, 401);
        assert!(takes(&[11, 1, 0, 0, copy], moved));
        assert!(takes(&[11, 3, 0, 0, 0], moved), "taken, no action named");
        assert!(!takes(&[11, 2, 0, 0, copy], moved));
        assert!(!takes(&[11, 1, 0, 0, moved], moved), "it would move the originals");
    }

    /// #448: what a program that asks gets.
    #[test]
    fn what_a_program_gets() {
        let f = Formats { targets: 1, timestamp: 2, list: 3 };
        assert_eq!([1, 2, 3, 4].map(|a| answer(a, &f)), [Answer::Formats, Answer::Time, Answer::List, Answer::No]);
    }
}
