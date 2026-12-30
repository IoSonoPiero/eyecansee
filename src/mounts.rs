//! The mount table of Linux, /proc/self/mounts.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    /// In a job of `once`, the table once it has been read.
    static KEPT: RefCell<Option<Option<Rc<str>>>> = const { RefCell::new(None) };
}

/// The table as it is now, or, in a job of `once`, as it was at its first question. `None`: it cannot be read.
pub(crate) fn text() -> Option<Rc<str>> {
    if let Some(kept) = KEPT.with_borrow(Clone::clone).flatten() {
        return Some(kept);
    }
    #[cfg(test)]
    READ.with(|n| n.set(n.get() + 1));
    let now: Rc<str> = std::fs::read_to_string("/proc/self/mounts").ok()?.into();
    KEPT.with_borrow_mut(|kept| _ = kept.as_mut().map(|kept| *kept = Some(now.clone())));
    Some(now)
}

/// `job`, on this thread, with the table read once: it asks of files of one disk alone. The table may grow old meanwhile: no
/// new path is taken from it after the first write.
pub(crate) fn once<T>(job: impl FnOnce() -> T) -> T {
    struct End;
    impl Drop for End {
        fn drop(&mut self) {
            KEPT.set(None);
        }
    }
    // In another one already: that has its end.
    let _end = KEPT.with_borrow(Option::is_none).then(|| {
        KEPT.set(Some(None));
        End
    });
    job()
}

/// Tests: `job`, on this thread, with `table` as the mount table.
#[cfg(test)]
pub(crate) fn pretend<T>(table: &str, job: impl FnOnce() -> T) -> T {
    once(|| {
        KEPT.set(Some(Some(table.into())));
        job()
    })
}

/// The mounts as /proc/self/mountinfo has them, which says also which folder of its disk each one shows; "" where there
/// is none.
pub(crate) fn info() -> String {
    #[cfg(test)]
    if let Some(made_up) = INFO.with_borrow(Clone::clone) {
        return made_up;
    }
    std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default()
}

#[cfg(test)]
thread_local! {
    /// How many times this thread read it.
    pub(crate) static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// What `info` says on this thread.
    pub(crate) static INFO: RefCell<Option<String>> = const { RefCell::new(None) };
}
