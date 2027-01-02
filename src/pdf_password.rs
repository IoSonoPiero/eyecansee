//! PDFs that ask a password to be opened (PDFPW, #425), without the interface: the passwords given
//! in this session, by the PDF's place (its folder's address and its path), and what the loader
//! does with them before it opens a PDF. The window that asks is `pdf_password_view`.
//!
//! A password stays in memory while EyeCanSee is open, never on disk nor in the log (Piero, 8/12).
//! A PDF of a phone or a server is read again into a new copy each time it is shown: its password
//! is kept by its place, not by the copy's name, and given to each copy.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::pdf::OnDisk;
use crate::pdf_engine::{Password, Unlocked};

/// The error of a PDF that asks a password, as the loader sends it: said as today, «The PDF is
/// protected by a password.» (`fault::load_error`; the detail after `\u{1}` is not shown).
pub(crate) const LOCKED: &str = "pdf-error-password\u{1}";
/// `LOCKED`, the engine able to take the password: the viewer asks it (`pdf_password_view`).
pub(crate) const ASK: &str = "pdf-error-password\u{1}ask";
/// `ASK` after a password that does not open it.
pub(crate) const WRONG: &str = "pdf-error-password\u{1}wrong";

/// Where a PDF is: its folder's address (`App::base`, `Loader::base`) and its path there.
pub(crate) type Place = (String, String);

/// The passwords given, each with whether it has opened its PDF already.
type Given = HashMap<Place, (Password, bool)>;

fn given() -> MutexGuard<'static, Given> {
    static GIVEN: LazyLock<Mutex<Given>> = LazyLock::new(Mutex::default);
    GIVEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a password was typed for the PDF at `place`.
pub(crate) fn is_given(place: &Place) -> bool {
    given().contains_key(place)
}

/// The password typed for the PDF at `place`, tried when it is read again (`open`).
pub(crate) fn give(place: Place, password: Password) {
    given().insert(place, (password, false));
}

/// The password typed for the PDF at `from` is that of `made` too, a new PDF made of it.
pub(crate) fn give_same(from: &Place, made: Place) {
    let mut g = given();
    if let Some(password) = g.get(from).cloned() {
        g.insert(made, password);
    }
}

/// Whether `e`, an error as the loader sends it, is that of a PDF that asks a password: `LOCKED`,
/// `ASK`, `WRONG`, or the engine's own with its detail. By its id, never by the words said.
pub(crate) fn locked(e: &str) -> bool {
    e.starts_with(LOCKED)
}

/// Whether the loader's error `e` says the viewer should ask the password.
pub(crate) fn asks(e: &str) -> bool {
    e == ASK || e == WRONG
}

/// Before `file`, the PDF at `place`, is opened: when it asks a password, the one given for it,
/// or, with none, whether the engine could take one (a try with none). `Err`: `ASK`, `WRONG` (the
/// password given does not open it, and is forgotten; `ASK` for one that did open it: the PDF was
/// written again with another, nobody typed a wrong one) or `LOCKED` (an engine before 1.4); a PDF
/// that asks none, or another error, is left to be opened as it is.
pub(crate) fn open(file: &OnDisk, place: &Place) -> Result<(), String> {
    match file.pages() {
        // Whatever the detail after the id (none, from the engine).
        Err(e) if locked(&e) => {}
        _ => return Ok(()),
    }
    let known = given().get(place).cloned();
    let (tried, opened) = known.clone().unwrap_or_default();
    let answer = file.unlock(&tried)?;
    let mut g = given();
    // Not another one given meanwhile.
    let same = known.is_some() && g.get(place) == known.as_ref();
    match answer {
        Unlocked::Open => {
            if same {
                g.insert(place.clone(), (tried, true));
            }
            Ok(())
        }
        Unlocked::OldEngine => Err(LOCKED.into()),
        Unlocked::Wrong => {
            if same {
                g.remove(place);
            }
            Err(if known.is_some() && !opened { WRONG } else { ASK }.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::fake;

    fn place(name: &str) -> Place {
        (format!("test-pdf-password-{}", std::process::id()), name.to_string())
    }

    fn copy(bytes: &[u8]) -> OnDisk {
        OnDisk::copy(bytes).unwrap()
    }

    /// A PDF that asks a password: the viewer asks; a wrong one said; the right one opens it, and
    /// is given again to the next copy of the same PDF (a phone's, a server's), not to another.
    #[test]
    fn the_password_given_opens_the_pdf_and_its_next_copies() {
        let _engine = crate::pdf::pretend_engine();
        let bytes = fake::locked(fake::file(3, None), "pässwörd €", false);
        let here = place("locked.pdf");
        let file = copy(&bytes);
        assert_eq!(file.pages(), Err(LOCKED.to_string()));
        assert_eq!(open(&file, &here), Err(ASK.to_string()));
        for wrong in ["", "passwörd €", "pässwörd", "PÄSSWÖRD €"] {
            give(here.clone(), Password::new(wrong));
            assert_eq!(open(&file, &here), Err(WRONG.to_string()), "{wrong:?}");
            assert_eq!(open(&file, &here), Err(ASK.to_string()), "{wrong:?} forgotten");
        }
        give(here.clone(), Password::new("pässwörd €"));
        assert_eq!(open(&file, &here), Ok(()));
        assert!(file.unlocked());
        assert_eq!(file.pages(), Ok(3));
        drop(file);
        // The next copy of the same PDF: opened with it.
        let again = copy(&bytes);
        assert!(!again.unlocked());
        assert_eq!(open(&again, &here), Ok(()));
        assert_eq!(again.pages(), Ok(3));
        // The same file at another place: asked.
        let elsewhere = copy(&bytes);
        assert_eq!(open(&elsewhere, &place("other.pdf")), Err(ASK.to_string()));
        assert!(!elsewhere.unlocked());
        // A new PDF made of it: its password is known.
        give_same(&here, place("made.pdf"));
        assert_eq!(open(&elsewhere, &place("made.pdf")), Ok(()));
    }

    /// N09.3 (audit 30/12): a PDF opened with its password, then written again with another one:
    /// the password kept is not said wrong, nobody typed it for the new file; the next one typed
    /// is, when it is.
    #[test]
    fn a_password_that_opened_is_not_said_wrong_later() {
        let _engine = crate::pdf::pretend_engine();
        let here = place("written-again.pdf");
        let locked = |with: &str| copy(&fake::locked(fake::file(3, None), with, false));
        give(here.clone(), Password::new("made-up one"));
        assert_eq!(open(&locked("made-up one"), &here), Ok(()));
        let file = locked("made-up two");
        assert_eq!(open(&file, &here), Err(ASK.to_string()));
        assert!(!is_given(&here), "kept though it opens nothing");
        give(here.clone(), Password::new("made-up one"));
        assert_eq!(open(&file, &here), Err(WRONG.to_string()), "typed, and wrong");
        give(here.clone(), Password::new("made-up two"));
        assert_eq!(open(&file, &here), Ok(()));
    }

    /// An engine before 1.4: no question, the notice of before; a PDF that asks none, untouched.
    #[test]
    fn an_old_engine_and_a_pdf_without_password() {
        let _engine = crate::pdf::pretend_engine();
        let old = copy(&fake::locked(fake::file(2, None), "x", true));
        assert_eq!(open(&old, &place("old.pdf")), Err(LOCKED.to_string()));
        give(place("old.pdf"), Password::new("x"));
        assert_eq!(open(&old, &place("old.pdf")), Err(LOCKED.to_string()));
        let open_pdf = copy(&fake::file(2, None));
        assert_eq!(open(&open_pdf, &place("open.pdf")), Ok(()));
        assert!(!open_pdf.unlocked());
        assert!(asks(ASK) && asks(WRONG) && !asks(LOCKED));
    }

    /// The password is said by none of the errors, nor by `{:?}`.
    #[test]
    fn the_password_is_never_said() {
        let _engine = crate::pdf::pretend_engine();
        let secret = "s3cret-wörd";
        let file = copy(&fake::locked(fake::file(1, None), "right", false));
        let here = place("secret.pdf");
        give(here.clone(), Password::new(secret));
        let e = open(&file, &here).unwrap_err();
        assert!(!e.contains(secret), "{e}");
        assert_eq!(format!("{:?}", Password::new(secret)), "Password(…)");
        for id in ["en", "it"] {
            let said = crate::i18n::I18n::new(id).load_error(&e);
            assert!(!said.contains(secret) && !said.contains("wrong"), "{said}");
        }
    }
}
