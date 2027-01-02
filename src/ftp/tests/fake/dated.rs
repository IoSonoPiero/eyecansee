//! FEAT, and MFMT on the files sent, as a server that lets its dates be written (DATSRV). A file sent
//! has the time of its arrival, here none: only MFMT gives it a date, and only once it is there.

use super::Seen;

impl Seen {
    /// The answer to the two commands; no other is known.
    pub(super) fn dates(&self, command: &str, asked: &str) -> String {
        match command {
            "FEAT" => self.feat(),
            "MFMT" => self.mfmt(asked),
            _ => "500 unknown command".into(),
        }
    }

    /// The answer to FEAT: `features`, a line each, as RFC 2389 writes them; unknown with none.
    fn feat(&self) -> String {
        self.date_asks.lock().unwrap().push("FEAT".into());
        match *self.features.lock().unwrap() {
            [] => "500 unknown command".into(),
            lines => format!("211-Features:\r\n{}211 End", lines.iter().map(|l| format!(" {l}\r\n")).collect::<String>()),
        }
    }

    /// The answer to MFMT `asked`, "20250715102030 /folder/name": refused for a name with `no-date`, and
    /// where FEAT does not give MFMT.
    fn mfmt(&self, asked: &str) -> String {
        self.date_asks.lock().unwrap().push(format!("MFMT {asked}"));
        if !self.features.lock().unwrap().contains(&"MFMT") {
            return "500 unknown command".into();
        }
        match asked.split_once(' ') {
            Some((date, path)) if self.stored.lock().unwrap().contains_key(path) && !path.contains("no-date") => {
                self.dated.lock().unwrap().insert(path.into(), date.into());
                format!("213 Modify={date}; {path}")
            }
            _ => "550 not dated".into(),
        }
    }

    /// The file sent as `path` arrived now: the date it had is gone.
    pub(super) fn arrived_now(&self, path: &str) {
        self.dated.lock().unwrap().remove(path);
    }

    /// The file sent as `from` is `to` now, with its date.
    pub(super) fn date_follows(&self, from: &str, to: &str) {
        let mut dated = self.dated.lock().unwrap();
        match dated.remove(from) {
            Some(date) => dated.insert(to.into(), date),
            None => dated.remove(to),
        };
    }
}
