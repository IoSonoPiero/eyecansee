//! Why a download (an add-on, an update) failed, in a few words the user can act on (CAE, Piero
//! 7/12: "Scaricamento non riuscito: io: failed to lookup address information: Temporary failure
//! in name resolution"). The kind of the error (`ureq::Error`, `std::io::ErrorKind`) chooses the
//! words, never its text; the raw text goes to the log. The words travel as ids of
//! `fault::TOLD` and are said in the user's language where they are shown (`I18n::told`).

use std::io::ErrorKind;

use crate::fault::said;
use crate::update::STALLED;

/// No network, no name server, no way to the server.
pub(crate) const NO_CONNECTION: &str = "download-no-connection";
/// The server did not answer in time, or answered with an error of its own (a 5xx code).
pub(crate) const NO_ANSWER: &str = "download-no-answer";
/// The file arrived, but not as it should be: another SHA-256, larger than expected, an archive
/// that does not unpack, the program missing from it (componenti 14: four ways of saying it).
pub(crate) const DAMAGED: &str = "download-damaged";
/// Anything else, a request the server refused (a 4xx code) too: it did answer (D359, D360).
pub(crate) const TRY_LATER: &str = "download-try-later";

/// The words for a request that failed, by the kind of the error.
pub(crate) fn request_id(e: &ureq::Error) -> &'static str {
    match e {
        ureq::Error::Io(_) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => NO_CONNECTION,
        ureq::Error::StatusCode(400..=499) => TRY_LATER,
        ureq::Error::Timeout(_) | ureq::Error::StatusCode(_) => NO_ANSWER,
        _ => TRY_LATER,
    }
}

/// The words for a read of a download's body that failed: a stall has its own (`STALLED`), the
/// errors of `ureq` as for a request, any other a connection lost.
pub(crate) fn read_id(e: &std::io::Error) -> &'static str {
    match e.get_ref().and_then(|x| x.downcast_ref::<ureq::Error>()) {
        Some(ureq::Error::Timeout(_)) => STALLED,
        Some(inner) => request_id(inner),
        None if e.kind() == ErrorKind::TimedOut => STALLED,
        None => NO_CONNECTION,
    }
}

/// The words for an error of this computer while a download is put in place (a folder, a file, a
/// program started): the system's own refusal when the user can act on it, otherwise `TRY_LATER`.
pub(crate) fn local_id(e: &std::io::Error) -> &'static str {
    crate::fault::io_brief(e).unwrap_or(TRY_LATER)
}

/// As `local_id`, while an archive is unpacked: data that does not decode is a damaged file.
pub(crate) fn unpacked_id(e: &std::io::Error) -> &'static str {
    match e.kind() {
        ErrorKind::InvalidData | ErrorKind::InvalidInput | ErrorKind::UnexpectedEof => DAMAGED,
        _ => local_id(e),
    }
}

/// A request of `what` (the add-on, the update) to the address `url` that failed: the raw text, with
/// the status code if the server gave one, and the address in the log.
pub(crate) fn request(what: &str, url: &str, e: &ureq::Error) -> String {
    log!("{what}: the download failed: {e}, asked {url}");
    said(request_id(e), "")
}

/// A read of the body of `what` that failed. A stall goes as the bare id, as before.
pub(crate) fn read(what: &str, e: &std::io::Error) -> String {
    log!("{what}: the download stopped: {e}");
    match read_id(e) {
        STALLED => STALLED.to_string(),
        id => said(id, ""),
    }
}

/// `what` arrived damaged: `why`, the precise case, in the log.
pub(crate) fn damaged(what: &str, why: impl std::fmt::Display) -> String {
    log!("{what}: the file arrived damaged: {why}");
    said(DAMAGED, "")
}

/// An error of this computer about `what` (`local_id`).
pub(crate) fn local(what: &str, e: &std::io::Error) -> String {
    log!("{what}: {e}");
    said(local_id(e), "")
}

/// An error of this computer while `what` is unpacked (`unpacked_id`).
pub(crate) fn unpacked(what: &str, e: &std::io::Error) -> String {
    log!("{what}: unpacking: {e}");
    said(unpacked_id(e), "")
}

/// Any other error about `what` (a release GitHub described in a way not understood, the
/// Microsoft Store): its text in the log, `TRY_LATER` for the user.
pub(crate) fn other(what: &str, e: impl std::fmt::Display) -> String {
    log!("{what}: {e}");
    said(TRY_LATER, "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::I18n;

    /// A made-up address.
    const ASKED: &str = "https://downloads.invalid/made-up.gz";

    /// D359, D360: a file that is not on the server (404), or any other request it refuses (403, too
    /// many of them), said "the server is not answering", though it had answered. Now "try again
    /// later", and the log has the code and the address asked.
    #[test]
    fn a_request_refused_is_not_a_server_that_does_not_answer() {
        use crate::audit_family_1::own_folder_with;
        let log = std::env::temp_dir().join(format!("eyecansee-download-404-{}.log", std::process::id()));
        if own_folder_with("download_fault::tests::a_request_refused_is_not_a_server_that_does_not_answer", &[("EYECANSEE_LOG", log.as_os_str())]) {
            let _ = std::fs::remove_file(&log);
            return;
        }
        for code in [404, 403, 400, 429, 499] {
            let e = ureq::Error::StatusCode(code);
            assert_eq!((request_id(&e), read_id(&e.into_io())), (TRY_LATER, TRY_LATER), "{code}");
            let said = request("component cad", ASKED, &ureq::Error::StatusCode(code));
            let shown = |lang: &str| crate::update::error_detail(&I18n::new(lang), &said);
            assert_eq!((shown("it").as_str(), shown("en").as_str()), ("riprova più tardi.", "try again later."), "{code}");
            let log = std::fs::read_to_string(std::env::var_os("EYECANSEE_LOG").unwrap()).unwrap();
            assert!(log.lines().any(|l| l.contains(&code.to_string()) && l.contains(ASKED)), "{code}: {log}");
        }
    }

    /// CAE: the words chosen by the kind of the error, never by its text.
    #[test]
    fn cae_words_by_kind_of_error() {
        let io = |kind: ErrorKind| std::io::Error::new(kind, "failed to lookup address information: Temporary failure in name resolution");
        assert_eq!(request_id(&ureq::Error::Io(io(ErrorKind::Other))), NO_CONNECTION);
        assert_eq!(request_id(&ureq::Error::HostNotFound), NO_CONNECTION);
        assert_eq!(request_id(&ureq::Error::ConnectionFailed), NO_CONNECTION);
        assert_eq!(request_id(&ureq::Error::Timeout(ureq::Timeout::Connect)), NO_ANSWER);
        for code in [500, 502, 503, 504] {
            assert_eq!(request_id(&ureq::Error::StatusCode(code)), NO_ANSWER, "{code}");
        }
        assert_eq!(request_id(&ureq::Error::TooManyRedirects), TRY_LATER);
        assert_eq!(request_id(&ureq::Error::Tls("bad certificate")), TRY_LATER);
        // The body: a stall keeps its own words; ureq's errors inside an io error as a request.
        assert_eq!(read_id(&ureq::Error::Timeout(ureq::Timeout::RecvBody).into_io()), STALLED);
        assert_eq!(read_id(&io(ErrorKind::TimedOut)), STALLED);
        assert_eq!(read_id(&ureq::Error::StatusCode(500).into_io()), NO_ANSWER);
        assert_eq!(read_id(&ureq::Error::Tls("x").into_io()), TRY_LATER);
        assert_eq!(read_id(&io(ErrorKind::ConnectionReset)), NO_CONNECTION);
        // This computer: the refusals the user can act on, the rest "try again later".
        assert_eq!(local_id(&io(ErrorKind::PermissionDenied)), "fault-denied-brief");
        assert_eq!(local_id(&io(ErrorKind::ReadOnlyFilesystem)), "fault-read-only-brief");
        assert_eq!(local_id(&io(ErrorKind::StorageFull)), "fault-no-space-brief");
        assert_eq!(local_id(&io(ErrorKind::NotFound)), TRY_LATER);
        assert_eq!(local_id(&io(ErrorKind::InvalidData)), TRY_LATER);
        assert_eq!(unpacked_id(&io(ErrorKind::InvalidData)), DAMAGED);
        assert_eq!(unpacked_id(&io(ErrorKind::UnexpectedEof)), DAMAGED);
        assert_eq!(unpacked_id(&io(ErrorKind::StorageFull)), "fault-no-space-brief");
    }

    /// CAE: what the windows show after "Scaricamento non riuscito:", in each language, without
    /// the system's English.
    #[test]
    fn cae_said_in_the_user_language() {
        let dns = ureq::Error::Io(std::io::Error::other("failed to lookup address information: Temporary failure in name resolution"));
        let it = I18n::new("it");
        let shown = |e: &str| it.t_args("video-component-error", &[("error", &crate::update::error_detail(&it, e))]);
        assert_eq!(shown(&request("component cad", ASKED, &dns)), "Scaricamento non riuscito: controlla la connessione a internet.");
        assert_eq!(shown(&request("component cad", ASKED, &ureq::Error::StatusCode(502))), "Scaricamento non riuscito: il server non risponde.");
        assert_eq!(shown(&damaged("component cad", "SHA-256 00, expected 11")), "Scaricamento non riuscito: il file è arrivato rovinato.");
        assert_eq!(shown(&other("update", "expected value at line 1 column 1")), "Scaricamento non riuscito: riprova più tardi.");
        let en = I18n::new("en");
        assert_eq!(crate::update::error_detail(&en, &request("update", ASKED, &dns)), "check your internet connection.");
        assert_eq!(crate::update::error_detail(&en, &said(DAMAGED, "")), "the file arrived damaged.");
        // A text that is not ours (no download gives one any more) is not shown as it is.
        assert_eq!(crate::update::error_detail(&it, "io: failed to lookup address information"), "riprova più tardi.");
    }
}
