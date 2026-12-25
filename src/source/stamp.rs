//! The size and the date of a file as its place gives them now, asked of the file itself and never
//! by reading its folder: what a save looks at before it puts another file in its place
//! (`replace::seen`).

use super::{Error, Store, dal};

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Stamp {
    /// `None`: an FTP server that does not tell sizes.
    pub size: Option<u64>,
    /// As the place writes it; empty when it gives none.
    pub modified: String,
}

impl Store {
    pub(crate) async fn stamp(&self, path: &str) -> Result<Stamp, Error> {
        crate::place_watch::watched(self.place(path), async {
            let (size, modified) = match self {
                Store::Dal(op) => dal::size_and_date(op, path).await?,
                Store::Mtp(phone) => phone.size_and_date_of(path).await?,
                Store::Sftp(server) => server.size_and_date(path).await?,
                Store::Ftp(server) => return server.size_and_date(path).await.map(|(size, modified)| Stamp { size, modified }),
            };
            Ok(Stamp { size: Some(size), modified })
        })
        .await
    }

    /// `size` before a file is copied to be moved, with its date (Unix seconds) where a server gives
    /// one to the second: SFTP in the same answer, FTP with MLST, asked beside SIZE (of a link MLST
    /// may give another size). One after the other, a move of small files took a fifth longer.
    pub(crate) async fn size_dated(&self, path: &str) -> Result<(u64, Option<i64>), Error> {
        match self {
            Store::Sftp(_) => self.stamp(path).await.map(|s| (s.size.unwrap_or(0), s.modified.parse().ok())),
            Store::Ftp(server) => {
                let (size, facts) = tokio::join!(self.size(path), server.facts(path));
                Ok((size?, facts.ok().flatten().and_then(|(_, date)| mlst_seconds(&date))))
            }
            _ => Ok((self.size(path).await?, None)),
        }
    }

    /// The date (Unix seconds) an FTP server listed the file `path` with, if its folder is one of
    /// the last listed: SIZE tells none, and asking would be one request more per file.
    pub(crate) fn listed_date(&self, path: &str) -> Option<i64> {
        match self {
            Store::Ftp(server) => server.listed_date(path),
            _ => None,
        }
    }

    /// `size_dated` once it was copied, `was` before: MLST alone where it says the same size, as of
    /// a link it may say another one than SIZE; no date asked where there was none.
    pub(crate) async fn size_dated_now(&self, path: &str, was: (u64, Option<i64>)) -> Result<(u64, Option<i64>), Error> {
        match self {
            Store::Sftp(_) => self.size_dated(path).await,
            Store::Ftp(server) if was.1.is_some() => match crate::place_watch::watched(self.place(path), server.facts(path)).await? {
                Some((size, date)) if size == was.0 => Ok((size, mlst_seconds(&date))),
                _ => Ok((self.size(path).await?, None)),
            },
            _ => Ok((self.size(path).await?, None)),
        }
    }

    /// Whether the file `path`, listed with the date `listed`, has surely another one now: asked of
    /// the file itself. No where that cannot be told: no date then or now, a date only to the minute
    /// (for which nothing is asked), the two written so that they cannot be compared.
    pub(crate) async fn redated(&self, path: &str, listed: &str) -> bool {
        let ftp = matches!(self, Store::Ftp(_));
        if listed.is_empty() || ftp && to_the_minute(listed) {
            return false;
        }
        let Ok(now) = self.stamp(path).await else { return false };
        let other = if ftp { mlst_seconds(&now.modified).is_some_and(|now| listed.parse() != Ok(now)) } else { differ(listed, &now.modified) };
        if other {
            log!("{path:?}: dated {listed:?} when it was listed, {:?} now", now.modified);
        }
        other
    }
}

/// Whether the date `listed` of an FTP server (Unix seconds) may be of LIST, which gives the minute
/// or the day, in the server's own time zone; that of MLSD, the same as MLST's, is one in sixty so.
fn to_the_minute(listed: &str) -> bool {
    listed.parse::<i64>().is_ok_and(|s| s % 60 == 0)
}

/// The date MLST gives ("20260101000001", then maybe a fraction; UTC) in Unix seconds, as the
/// listing has that of MLSD. `None` for that of MDTM: a server with no MLST has no MLSD.
fn mlst_seconds(modified: &str) -> Option<i64> {
    let whole = modified.split('.').next().filter(|w| w.len() == 14 && w.bytes().all(|b| b.is_ascii_digit()))?;
    Some(jiff::civil::DateTime::strptime("%Y%m%d%H%M%S", whole).ok()?.to_zoned_datetime(jiff::tz::TimeZone::UTC).ok()?.timestamp().as_second())
}

/// Two dates of a listing and of the file itself, on any other place: two instants, to the second,
/// or two times of a phone's clock, which has no zone. One of each cannot be compared.
fn differ(listed: &str, now: &str) -> bool {
    let instant = |s: &str| s.parse::<i64>().ok().or_else(|| Some(s.parse::<jiff::Timestamp>().ok()?.as_second()));
    match (instant(listed), instant(now)) {
        (Some(listed), Some(at)) => listed != at,
        (None, None) => !listed.is_empty() && !now.is_empty() && listed != now,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another date only where it surely is one. Made-up dates.
    #[test]
    fn another_date_only_when_sure() {
        for (listed, now, other) in [
            ("1767225601", "1767225601", false),
            ("1767225601", "1767225602", true),
            ("2026-01-01T00:00:01", "2026-01-01T00:00:01", false),
            ("2026-01-01T00:00:01", "2026-01-01T00:00:03", true),
            ("2026-01-01T00:00:01.25Z", "2026-01-01T00:00:01Z", false),
            ("2026-01-01T00:00:01Z", "2026-01-01T00:00:03Z", true),
            // A phone that gives the date with its zone in one place alone, or in one gives none.
            ("2026-01-01T00:00:01", "1767225601", false),
            ("2026-01-01T00:00:01", "", false),
            ("", "1767225601", false),
        ] {
            assert_eq!(differ(listed, now), other, "{listed:?}, then {now:?}");
        }
        assert_eq!(["20260101000001", "20260101000001.999"].map(mlst_seconds), [Some(1767225601); 2]);
        // MDTM's, none, and one that is no date.
        assert_eq!(["2026-01-01 00:00:01", "", "20261301000001"].map(mlst_seconds), [None; 3]);
        assert_eq!(["1767225600", "1767225601", "0"].map(to_the_minute), [true, false, true]);
    }
}
