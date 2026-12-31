//! The time the engine has to say its hello (`FIRST_START`, `START`): longer at the first start of
//! a program, whose file Windows and the antivirus read before it runs (seen on Windows 11, 21/12).

use super::*;

/// How late the pretend engines say their hello: past `SHORT`, well within `long`.
const LATE: u64 = 1000;
const SHORT: Duration = Duration::from_millis(300);

/// The time of a first start that is not reached.
fn long() -> Duration {
    crate::test_wait::limit(60)
}

/// An engine for the pretend ones started in `place`, with these times for the hello.
fn starting(place: fn(&mut Command) -> container::Boxed, first_start: Duration) -> &'static Engine {
    Box::leak(Box::new(Engine { place, first_start, later_start: SHORT, ..patient() }))
}

/// A PDF of five bytes: the count of the pretend engines that are given the files.
fn five(dir: &Path) -> PathBuf {
    let pdf = dir.join("a.pdf");
    std::fs::write(&pdf, b"12345").unwrap();
    pdf
}

/// A box in which the engine ends at once, without its hello.
fn box_it_ends_in(cmd: &mut Command) -> container::Boxed {
    protocol_2::pretend_box(cmd.arg(fake_engine::PROBE))
}

/// Only the first start of a program waits longer; another program (the add-on updated) has its own.
/// The later start is of an engine that never says its hello: one that said it `LATE` could be
/// heard by a test held up for that long.
#[test]
fn only_the_first_start_waits_longer() {
    let e = starting(container::unboxed, long());
    let file = Path::new("/x/a.pdf");
    let slow = fake("late", HELLO, &format!("late-once {LATE} {GOOD}"));
    assert_eq!(e.count(&slow, file), Ok(3), "the first start");
    *e.running.lock().unwrap() = None;
    let t = Instant::now();
    let (id, detail) = e.count(&slow, file).unwrap_err();
    assert_eq!((id.as_str(), detail.as_str()), (FAILED, "the engine did not say hello"), "a later start");
    assert!(t.elapsed() < long(), "a later start waited as the first: {:?}", t.elapsed());
    let updated = fake("late-updated", HELLO, &format!("late {LATE} {GOOD}"));
    assert_eq!(e.count(&updated, file), Ok(3), "another program");
}

/// A slow first start stays in its box: it was started again outside it.
#[test]
fn a_slow_first_start_stays_in_its_box() {
    let dir = scratch("late-box");
    let slow = fake("late-box", HELLO, &format!("late {LATE} given"));
    let e = starting(protocol_2::pretend_box, long());
    assert_eq!(e.count(&slow, &five(&dir)), Ok(5));
    assert!(e.running.lock().unwrap().as_ref().unwrap().child.boxed);
    assert_eq!(starts_of(&slow), 1);
}

/// One that ends at once in its box leaves its time to the start outside it, the first in truth.
#[test]
fn the_rest_of_the_time_outside_the_box() {
    let dir = scratch("late-outside");
    let slow = fake("late-outside", HELLO, &format!("late {LATE} given"));
    let e = starting(box_it_ends_in, long());
    assert_eq!(e.count(&slow, &five(&dir)), Ok(5));
    assert!(!e.running.lock().unwrap().as_ref().unwrap().child.boxed);
}

/// One that never says its hello takes the long time once, then the short one outside its box, and
/// is an error.
#[test]
fn an_engine_that_never_says_hello_is_given_up() {
    let dir = scratch("late-never");
    let mute = fake("late-never", HELLO, "late 600000 given");
    let first = Duration::from_secs(2);
    let e = starting(protocol_2::pretend_box, first);
    let t = Instant::now();
    assert_eq!(e.count(&mute, &five(&dir)).unwrap_err().0, FAILED);
    let took = t.elapsed();
    assert!(took >= first + SHORT && took < long(), "{took:?}");
    assert!(starts_of(&mute) <= 2 && e.pid().is_none());
}

/// The times of EyeCanSee itself.
#[test]
fn the_times_of_eyecansee() {
    let e = Engine::new(WAIT, IDLE);
    assert_eq!([e.first_start, e.later_start].map(|t| t.as_secs()), [30, 10]);
}
