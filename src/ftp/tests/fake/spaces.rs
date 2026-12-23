//! LIST of a server that puts spaces of its own before the names (SPX, 23/12), made up: two more
//! than the one that ends the column of the date, in `/pad/` and `/pad-two/`; in `/pad-years/` one
//! more, only after a year, narrower than a time.

use super::Kind;

/// The line of LIST of the item `name` of the real folder `dir`; `None`: not a folder of these.
pub(super) fn line(dir: &str, name: &str, kind: &Kind) -> Option<String> {
    let date = match (dir, name) {
        ("pad" | "pad-two", _) => "Oct 30 09:10  ",
        ("pad-years", "x.jpg") => "Oct 30 09:10",
        ("pad-years", _) => "Oct 30  2025 ",
        _ => return None,
    };
    match kind {
        Kind::File(c) => Some(format!("-rw-r--r--    1 me       users {:>11} {date} {name}\r\n", c.len())),
        _ => Some(format!("drwxr-xr-x    2 me       users        4096 {date} {name}\r\n")),
    }
}
