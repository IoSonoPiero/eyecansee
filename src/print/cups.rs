//! The printable area of the printer chosen, from CUPS on this computer (TPM, #385). GNOME's print
//! portal gives the margins GTK keeps for each paper (for A4: 6.35 mm, 14.224 mm at the bottom),
//! not the printer's: with a printer that prints up to 5 mm from each edge, "Shrink to printable
//! area" made an A4 page 93 % of its size instead of 95 %, with more white below than above
//! (16/12, `rapporti/giorno-2026-12-16/stampa-margini-fable.md` in the notes). After the window,
//! the printer's PPD is asked of the CUPS of this computer, only `localhost` (the PPDs in
//! `/etc/cups/ppd` are not readable by the user); its `*ImageableArea` for the paper chosen gives
//! the margins. Whatever goes wrong, `None`: the window's margins stay.

use std::time::Duration;

/// The CUPS of this computer, never another one.
pub(super) const LOCAL: &str = "http://localhost:631";
/// The longest wait for CUPS: the print waits for it.
const WAIT: Duration = Duration::from_secs(2);
/// The most read of a PPD (the largest drivers' are a few hundred KB).
const MOST: u64 = 4 * 1024 * 1024;
/// Millimetres in a point.
const POINT_MM: f64 = 25.4 / 72.0;

/// The PPD of the print queue `queue` from the CUPS at `base`: `None` for a name that would not be
/// a plain path, when CUPS does not answer in `WAIT`, or answers anything but the file. No proxy
/// (the request does not leave the computer), no redirect.
pub(super) fn ppd(base: &str, queue: &str) -> Option<String> {
    ppd_within(base, queue, WAIT)
}

/// `ppd`, CUPS waited for `wait` at most.
fn ppd_within(base: &str, queue: &str, wait: Duration) -> Option<String> {
    if !plain_queue(queue) {
        log!("print: printer {queue:?}: not asked to CUPS");
        return None;
    }
    let agent: ureq::Agent = ureq::Agent::config_builder().proxy(None).max_redirects(0).timeout_global(Some(wait)).user_agent(concat!("EyeCanSee/", env!("CARGO_PKG_VERSION"))).build().into();
    let read = agent.get(format!("{base}/printers/{queue}.ppd")).call().and_then(|mut r| match r.status().as_u16() {
        200 => r.body_mut().with_config().limit(MOST).lossy_utf8(true).read_to_string().map(Some),
        _ => Ok(None),
    });
    match read {
        Ok(Some(text)) => Some(text),
        Ok(None) => {
            log!("print: CUPS gave no PPD for {queue}");
            None
        }
        Err(e) => {
            log!("print: CUPS: {e}");
            None
        }
    }
}

/// A print queue's name that goes in the path as it is: letters, digits and `_ - . @ +`, the
/// characters of the names CUPS makes.
fn plain_queue(queue: &str) -> bool {
    !queue.is_empty() && queue.len() <= 127 && queue.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.@+".contains(&b))
}

/// The margins, in millimetres, top, right, bottom, left, of the paper named `paper` in the PPD
/// text `ppd` (the portal's `PPDName`): its `*ImageableArea` (left, bottom, right, top, in points
/// from the lower left corner of the paper upright) within its `*PaperDimension` (width, height),
/// which must be the paper of the window, `width` × `height` millimetres, to a millimetre. `None`
/// when the PPD does not have that paper or its numbers do not make an area on it.
pub(super) fn margins(ppd: &str, paper: &str, width: f64, height: f64) -> Option<[f64; 4]> {
    let [llx, lly, urx, ury] = numbers::<4>(entry(ppd, "ImageableArea", paper)?)?;
    let [w, h] = numbers::<2>(entry(ppd, "PaperDimension", paper)?)?;
    if (w * POINT_MM - width).abs() > 1.0 || (h * POINT_MM - height).abs() > 1.0 {
        return None;
    }
    // A hair below 0 is a rounding of a borderless paper; more is no area.
    let margins = [h - ury, w - urx, lly, llx];
    if margins.iter().any(|m| !m.is_finite() || *m < -0.5) {
        return None;
    }
    let [top, right, bottom, left] = margins.map(|m| m.max(0.0) * POINT_MM);
    (top + bottom < height && left + right < width).then_some([top, right, bottom, left])
}

/// The value of the PPD line `*<key> <option>[/<translation>]: "<value>"`, without its quotes:
/// not `*Default<key>`, and `A4` is not `A4.Borderless`.
fn entry<'a>(ppd: &'a str, key: &str, option: &str) -> Option<&'a str> {
    ppd.lines().find_map(|line| {
        let rest = line.strip_prefix('*')?.strip_prefix(key)?.strip_prefix([' ', '\t'])?;
        let (name, value) = rest.split_once(':')?;
        let name = name.split_once('/').map_or(name, |(n, _)| n).trim();
        (name == option).then(|| value.trim().trim_matches('"'))
    })
}

/// Exactly `N` numbers, apart by spaces.
fn numbers<const N: usize>(text: &str) -> Option<[f64; N]> {
    let v: Vec<f64> = text.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
    v.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    /// A made-up PPD, not of a real printer: on A4 (595.28 × 841.89 points) a different margin on
    /// each side (10, 20, 30 and 40 points from the top, right, bottom and left), a borderless A4
    /// first, a translation, the defaults and Windows line ends.
    const MADE_UP: &str = "*PPD-Adobe: \"4.3\"\r\n\
        *DefaultImageableArea: A4\r\n\
        *ImageableArea A4.Borderless/A4 (borderless): \"0 0 595.28 841.89\"\r\n\
        *PaperDimension A4.Borderless/A4 (borderless): \"595.28 841.89\"\r\n\
        *ImageableArea A4/A4 made up for the tests: \"40 30 575.28 831.89\"\r\n\
        *PaperDimension A4/A4 made up for the tests: \"595.28 841.89\"\r\n\
        *ImageableArea A5: \"14.17 14.17 405.35 581.10\"\r\n\
        *PaperDimension A5: \"419.53 595.28\"\r\n";

    const A4: (f64, f64) = (210.0, 297.0);

    fn close(a: [f64; 4], b: [f64; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
    }

    /// The four margins from the lower left corner the PPD counts from, each on its side.
    #[test]
    fn margins_of_the_paper_chosen() {
        let m = margins(MADE_UP, "A4", A4.0, A4.1).unwrap();
        assert!(close(m, [10.0, 20.0, 30.0, 40.0].map(|p| p * POINT_MM)), "{m:?}");
        assert_eq!(margins(MADE_UP, "A4.Borderless", A4.0, A4.1), Some([0.0; 4]));
        assert!(margins(MADE_UP, "A5", 148.0, 210.0).is_some());
    }

    /// No margins when the PPD does not have the paper, has another size under its name, or
    /// numbers that make no area on it: the window's stay.
    #[test]
    fn no_margins_unless_they_fit() {
        assert_eq!(margins(MADE_UP, "Letter", 215.9, 279.4), None, "not in the PPD");
        assert_eq!(margins(MADE_UP, "A4", 215.9, 279.4), None, "another size");
        assert_eq!(margins(MADE_UP, "a4", A4.0, A4.1), None, "names as they are");
        assert_eq!(margins("", "A4", A4.0, A4.1), None);
        let odd = |area: &str| format!("*ImageableArea A4: \"{area}\"\n*PaperDimension A4: \"595.28 841.89\"\n");
        assert_eq!(margins(&odd("40 30 575.28"), "A4", A4.0, A4.1), None, "three numbers");
        assert_eq!(margins(&odd("40 30 x 831.89"), "A4", A4.0, A4.1), None);
        assert_eq!(margins(&odd("600 30 575.28 831.89"), "A4", A4.0, A4.1), None, "left of the right edge");
        assert_eq!(margins(&odd("-20 30 575.28 831.89"), "A4", A4.0, A4.1), None, "off the paper");
        assert_eq!(margins(&odd("0 0 595.2800001 841.89"), "A4", A4.0, A4.1), Some([0.0; 4]), "rounding");
    }

    #[test]
    fn only_plain_queue_names() {
        assert!(plain_queue("Made-up_printer.2@desk+"));
        for name in ["", "a/b", "a b", "a?b", "a#b", "a%2Fb", "a\nb", "à"] {
            assert!(!plain_queue(name), "{name:?}");
        }
        assert!(!plain_queue(&"a".repeat(128)), "too long");
    }

    /// A pretend CUPS on a port of this computer that answers one request with `answer`; the path
    /// asked comes back on the channel.
    fn pretend_cups(answer: &'static str) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut first = String::new();
            let mut reader = BufReader::new(s.try_clone().unwrap());
            reader.read_line(&mut first).unwrap();
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                line.clear();
            }
            let _ = tx.send(first.split_whitespace().nth(1).unwrap_or_default().to_string());
            let _ = s.write_all(answer.as_bytes());
        });
        (base, rx)
    }

    /// The PPD of the queue is asked at `/printers/<queue>.ppd` and read.
    #[test]
    fn the_ppd_of_the_queue() {
        let (base, asked) = pretend_cups("HTTP/1.1 200 OK\r\nContent-Length: 12\r\nConnection: close\r\n\r\n*PPD-Adobe: ");
        assert_eq!(patient(&base, "Made-up_printer").as_deref(), Some("*PPD-Adobe: "));
        assert_eq!(asked.recv().unwrap(), "/printers/Made-up_printer.ppd");
    }

    /// `ppd` with the time a busy computer may need: in `WAIT` alone the pretend CUPS might not
    /// have answered, and "no PPD" would say nothing of its answer.
    fn patient(base: &str, queue: &str) -> Option<String> {
        ppd_within(base, queue, crate::test_wait::limit(crate::test_wait::SECS))
    }

    /// No queue of that name, a redirect, nobody listening, or a name that is not plain: no PPD,
    /// and nothing asked for the name.
    #[test]
    fn no_ppd_when_cups_does_not_give_it() {
        let (base, asked) = pretend_cups("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        assert_eq!(patient(&base, "Made-up_printer"), None);
        asked.recv().expect("not asked");
        // Redirected to another pretend CUPS, which would give the PPD.
        let (there, elsewhere) = pretend_cups("HTTP/1.1 200 OK\r\nContent-Length: 12\r\nConnection: close\r\n\r\n*PPD-Adobe: ");
        let to = format!("HTTP/1.1 302 Found\r\nLocation: {there}/x.ppd\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let (base, asked) = pretend_cups(to.leak());
        assert_eq!(patient(&base, "Made-up_printer"), None, "a redirect is not followed");
        asked.recv().expect("not asked");
        assert!(elsewhere.try_recv().is_err(), "asked where the redirect said");
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert_eq!(patient(&format!("http://127.0.0.1:{closed}"), "Made-up_printer"), None);
        assert_eq!(patient("http://127.0.0.1:9", "../admin"), None);
    }

    /// The real CUPS of this computer, with the queue named in `EYECANSEE_PRINTER` and its A4 (or
    /// `EYECANSEE_PAPER`, with `EYECANSEE_PAPER_MM` "width height"): the PPD read and its margins.
    #[test]
    #[ignore = "needs CUPS on this computer and a print queue: EYECANSEE_PRINTER"]
    fn cups_margins_live() {
        let queue = std::env::var("EYECANSEE_PRINTER").expect("EYECANSEE_PRINTER");
        let paper = std::env::var("EYECANSEE_PAPER").unwrap_or_else(|_| "A4".into());
        let size = std::env::var("EYECANSEE_PAPER_MM").ok().and_then(|s| numbers::<2>(&s)).unwrap_or([A4.0, A4.1]);
        let text = ppd(LOCAL, &queue).expect("the PPD of the queue");
        let m = margins(&text, &paper, size[0], size[1]).expect("the margins of the paper");
        println!("{queue} {paper}: top {:.2}, right {:.2}, bottom {:.2}, left {:.2} mm", m[0], m[1], m[2], m[3]);
    }
}
