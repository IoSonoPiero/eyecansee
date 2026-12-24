//! Audit of 2026-11-17, phones and servers (wave 7): tests of the whole app without a screen, on
//! a server of their own on 127.0.0.1 (`fake_ftps`). Each runs in a folder of its own
//! (`audit_family_1::own_folder`): settings, cache and `known_certs` are never the user's.

mod fake_ftps;

use crate::App;
use crate::audit_family_1::{Harness, own_folder};

/// The address of the folder `album/` of `server`, with the user and `password` in it.
fn album(server: &fake_ftps::Server, password: &str) -> String {
    format!("ftps://tester:{password}@127.0.0.1:{}/album/", server.port)
}

/// Started on `address`, until the question about the server's certificate is open (drawn once).
fn asked(address: &str) -> Harness {
    let mut h = Harness::start(address);
    h.until(|a| a.host_ask, "the question about the certificate");
    h.frame(Vec::new());
    h
}

/// The question answered as a key would: Trust (`true`) or Cancel.
fn answer(h: &mut Harness, trust: bool) {
    h.app.key_answer = Some(trust);
    h.frame(Vec::new());
    assert!(!h.app.host_ask, "the question still open after the answer");
}

fn known_certs() -> String {
    std::fs::read_to_string(crate::settings::config_path("known_certs").unwrap()).unwrap_or_default()
}

/// Audit 2.14: an FTPS server never seen, opened with the password in the address (as a link or
/// File > Open location gives it, the server not saved). After Trust the address opened again
/// from the bar, which never holds the password: the login went without it, was refused, and the
/// password had to be typed again. The folder must open with the password typed the first time.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn audit_2_14_password_kept_after_trust() {
    if own_folder("audit_servers::audit_2_14_password_kept_after_trust") {
        return;
    }
    let server = fake_ftps::start("secret");
    let mut h = asked(&album(&server, "secret"));
    answer(&mut h, true);
    h.until(|a: &App| !a.files().is_empty() || a.open_address.is_some(), "the folder, or the form asking for the password");
    eprintln!("logins: {:?}", server.logins());
    assert!(h.app.open_address.is_none(), "the password was asked again");
    assert!(h.app.error.is_none(), "an error left in the bar: {:?}", h.app.error);
    assert_eq!(h.app.files().len(), 1, "album/ listed");
    assert!(server.logins().iter().all(|l| l == "PASS ok"), "a login without the password typed: {:?}", server.logins());
}

/// SAL2: an image of a server turned, and left with Save: the question names this folder's Trash.
/// The server takes no file (as one gone meanwhile): the image to send is kept, and the viewer
/// stays on the photo, its turn still to save.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_on_leaving_that_the_server_refuses_stays_there() {
    if own_folder("audit_servers::a_save_on_leaving_that_the_server_refuses_stays_there") {
        return;
    }
    let server = fake_ftps::start("secret");
    let mut h = asked(&album(&server, "secret"));
    answer(&mut h, true);
    h.until(|a: &App| !a.files().is_empty(), "the folder");
    h.keep_painted = true;
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0), "a.png shown");
    h.app.act = Some(crate::actions::Act::Transform(crate::transform::Op::Cw, None));
    h.frame(Vec::new());
    h.app.close_viewer();
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let says = crate::save_dialogs::plain(&h.app.i18n.t_args("rc-leave-folder", &[("name", "a.png")]));
    assert!(h.visible(says.lines().nth(2).unwrap()), "{says}: {:?}", h.painted);
    h.key(crate::audit_family_1::enter());
    assert!(h.app.after_turn.is_none() && h.app.after_save.is_some(), "Save not pressed");
    h.until(|a| a.after_save.is_none(), "the save refused");
    assert!(h.app.saving.is_empty() && !h.app.kept.is_empty(), "error {:?}", h.app.error);
    assert!(h.app.viewing == Some(0) && h.app.turn_unsaved(), "left, or the turn lost");
}

/// Audit 2.10: the certificate of an FTPS server refused (Cancel) stayed waiting in memory, and
/// the next question about a server (an SFTP server never seen) asked about that certificate
/// again, Trust adding it to the known ones. And Trust saved the certificate waiting at the
/// moment of the click, not the one shown: another connection failing meanwhile (a second server
/// with a certificate of its own) put its own there.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn audit_2_10_refused_certificate_forgotten() {
    if own_folder("audit_servers::audit_2_10_refused_certificate_forgotten") {
        return;
    }
    let (first, second) = (fake_ftps::start("secret"), fake_ftps::start("secret"));
    let mut h = asked(&album(&first, "secret"));
    answer(&mut h, false);
    assert!(crate::ftp::unknown().is_none(), "the certificate refused still waits: it would be asked about with the next server");
    assert!(known_certs().is_empty(), "a certificate refused was trusted: {}", known_certs());
    // Asked again, and meanwhile a connection to the second server fails on its certificate.
    h.app.refresh();
    h.until(|a| a.host_ask, "the question about the first server again");
    h.frame(Vec::new());
    let target = crate::ftp::Target { host: "127.0.0.1".into(), port: second.port, user: "tester".into(), password: "secret".into(), secure: true };
    let other = h.app.rt.block_on(crate::ftp::Server::shared(target).home());
    assert!(matches!(other, Err(("error-cert-unknown", _))), "the second server: {other:?}");
    // An SFTP server never seen, refused meanwhile, would be asked about its key, not this.
    assert!(crate::host_question::Question::of("error-host-unknown").is_none(), "an SFTP question would show a certificate");
    answer(&mut h, true);
    let (shown, other) = (format!("127.0.0.1:{} ", first.port), format!("127.0.0.1:{} ", second.port));
    assert!(known_certs().contains(&shown) && !known_certs().contains(&other), "trusted: {:?}, the one asked about: {shown:?}", known_certs());
}

/// The folder shown is listed, on a place whose address starts with `base`.
fn listed_on(a: &App, base: &str) -> bool {
    a.base.starts_with(base) && a.listings.get(&a.dir).is_some_and(Result::is_ok)
}

/// #206: away from a phone or a server and back by its row in the left panel, it opened again at
/// its first folder, not at the folder that was open there. A server stands in for the phone
/// (`open_device`, the same way): the phone itself is tried by hand. A folder gone meanwhile:
/// its first folder, as before.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn back_on_a_device_reopens_its_last_folder() {
    if own_folder("audit_servers::back_on_a_device_reopens_its_last_folder") {
        return;
    }
    use crate::audit_family_1::{fake_ftp, folder};
    let local = folder("206-local", &["a.png"]);
    let png = std::fs::read(local.join("a.png")).unwrap();
    let mut tree = fake_ftp::Tree::default();
    tree.folder("/album", &[("a.png", &png)]);
    tree.folder("/album/2024", &[("b.png", &png)]);
    let (target, tree) = fake_ftp::start(tree);
    let device = crate::devices::Device { name: "Server".into(), path: format!("ftp://tester:x@127.0.0.1:{}/", target.port), phone: true, serial: None, block: None, internal: false };
    let mut h = Harness::new(&local);
    let ctx = h.ctx.clone();
    h.app.open_device(&ctx, &device);
    h.until(|a| listed_on(a, "ftp://"), "the server's first folder");
    h.app.set_dir("album/2024/".into());
    h.until(|a| !a.files().is_empty(), "album/2024/ listed");
    let back_home = |h: &mut Harness| {
        h.app.open_source(&ctx, &format!("{}/", local.display()));
        h.until(|a| listed_on(a, "/"), "the computer's folder");
    };
    back_home(&mut h);
    h.app.open_device(&ctx, &device);
    h.until(|a| listed_on(a, "ftp://"), "the server again");
    assert_eq!(h.app.dir, "album/2024/", "back on the server: not the folder open there before");
    // The folder gone meanwhile: the first folder.
    back_home(&mut h);
    tree.lock().unwrap().folders.remove("/album/2024");
    h.app.open_device(&ctx, &device);
    h.until(|a| listed_on(a, "ftp://") && a.dir.is_empty(), "the server's first folder, album/2024/ being gone");
}

/// Audit 15/12 T.2: on a server, a folder the user may not read, entered from another folder of
/// the server. It went back to the home folder, saying the server could not be reached, while the
/// server had answered. Piero, 15/12: «una cartella senza permesso dice "permesso negato" e si
/// resta dove si era»: the folder entered from, its grid, access denied said in the bar.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_server_folder_not_allowed_stays_where_it_was() {
    if own_folder("audit_servers::a_server_folder_not_allowed_stays_where_it_was") {
        return;
    }
    use crate::audit_family_1::{fake_ftp, folder};
    let local = folder("t2-local", &["a.png"]);
    let png = std::fs::read(local.join("a.png")).unwrap();
    let mut tree = fake_ftp::Tree::default();
    tree.folder("/album", &[("a.png", &png)]);
    tree.folder("/album/locked", &[("b.png", &png)]);
    tree.denied.insert("/album/locked".into());
    let (target, _tree) = fake_ftp::start(tree);
    let mut h = Harness::start(&format!("ftp://tester:x@127.0.0.1:{}/album/", target.port));
    h.until(|a| listed_on(a, "ftp://") && a.files().len() == 1, "album/ listed");
    let from = h.app.dir.clone();
    h.app.set_dir(format!("{from}locked/"));
    h.until(|a| !a.waiting() && a.listing_pending.is_empty(), "the answer about locked/");
    let said = h.app.i18n.fault(crate::fault::Kind::Denied, Some("locked"));
    assert_eq!((h.app.base.starts_with("ftp://"), h.app.dir.clone(), h.app.error.clone()), (true, from, Some(said)), "not left on album/ with access denied said");
    assert!(h.app.shown_listing().is_some_and(|l| l.files.len() == 1), "album/'s grid not shown again");
}

/// Audit 15/12 T.2, point 3: a folder of a server gone meanwhile (deleted by another program
/// while the grid still showed it), entered from another folder of the server, or typed in the
/// bar. It went back to the home folder, saying the server could not be reached, while the server
/// had answered. Piero, 15/12: «resto nella cartella dove ero, con "Non trovato: …". La griglia si
/// rilegge, così la cartella che non c'è più sparisce.»
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_server_folder_gone_stays_where_it_was() {
    if own_folder("audit_servers::a_server_folder_gone_stays_where_it_was") {
        return;
    }
    use crate::audit_family_1::{fake_ftp, folder};
    let local = folder("t2-gone-local", &["a.png"]);
    let png = std::fs::read(local.join("a.png")).unwrap();
    let mut tree = fake_ftp::Tree::default();
    tree.folder("/album", &[("a.png", &png)]);
    tree.folder("/album/gone", &[("b.png", &png)]);
    let (target, tree) = fake_ftp::start(tree);
    let mut h = Harness::start(&format!("ftp://tester:x@127.0.0.1:{}/album/", target.port));
    h.until(|a| listed_on(a, "ftp://") && a.files().len() == 1, "album/ listed");
    let from = h.app.dir.clone();
    let shows_gone = |a: &App| a.shown_listing().is_some_and(|l| l.dirs.iter().any(|d| d.contains("gone")));
    assert!(shows_gone(&h.app), "album/gone/ not in the grid");
    // Deleted by another program: out of the server and out of its folder's listing.
    {
        let mut t = tree.lock().unwrap();
        t.folders.remove("/album/gone");
        t.folders.get_mut("/album").unwrap().retain(|(n, _)| n != "gone");
    }
    let not_found = h.app.i18n.error(crate::source::NOT_FOUND, "\u{1}");
    let not_found = not_found.split('\u{1}').next().unwrap_or_default().to_string();
    h.app.set_dir(format!("{from}gone/"));
    h.until(|a| !a.waiting() && a.listing_pending.is_empty(), "the answer about gone/, and album/ read again");
    assert_eq!((h.app.base.starts_with("ftp://"), h.app.dir.clone()), (true, from.clone()), "not left on album/: {:?}", h.app.error);
    assert!(h.app.error.as_deref().is_some_and(|e| e.starts_with(&not_found) && e.contains("gone")), "not said as not found: {:?}", h.app.error);
    assert!(h.app.shown_listing().is_some_and(|l| l.files.len() == 1) && !shows_gone(&h.app), "album/ not read again, gone/ still in its grid");
    // Typed in the bar: the same.
    h.app.error = None;
    let ctx = h.ctx.clone();
    h.app.open_source(&ctx, &format!("ftp://tester@127.0.0.1:{}/album/never/", target.port));
    h.frame(Vec::new());
    h.until(|a| !a.waiting() && a.listing_pending.is_empty(), "the answer about never/");
    assert_eq!((h.app.base.starts_with("ftp://"), h.app.dir.clone()), (true, from), "typed: not left on album/: {:?}", h.app.error);
    assert!(h.app.error.as_deref().is_some_and(|e| e.starts_with(&not_found) && e.contains("never")), "typed: not said as not found: {:?}", h.app.error);
    assert!(h.app.shown_listing().is_some_and(|l| l.files.len() == 1), "typed: album/'s grid not shown again");
}

/// Audit 15/12 T.2, point 4: the password of a server changed while it is open, the login of a
/// new connection refused as the user enters another of its folders. It went back to the home
/// folder, saying the server could not be reached. Piero, 15/12: «chiede di nuovo la password,
/// come faceva la 0.78.0»: File > Open location, on the folder entered, asks for it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_server_password_changed_asks_for_it_again() {
    if own_folder("audit_servers::a_server_password_changed_asks_for_it_again") {
        return;
    }
    use crate::audit_family_1::{fake_ftp, folder};
    // Made-up passwords, for these tests only.
    let (old, new) = ("Made-up-old-for-the-tests", "Made-up-new-for-the-tests");
    let local = folder("t2-password-local", &["a.png"]);
    let png = std::fs::read(local.join("a.png")).unwrap();
    let mut tree = fake_ftp::Tree { password: Some(old.into()), ..Default::default() };
    tree.folder("/album", &[("a.png", &png)]);
    tree.folder("/album/sub", &[("b.png", &png)]);
    let (target, tree) = fake_ftp::start(tree);
    let mut h = Harness::start(&format!("ftp://tester:{old}@127.0.0.1:{}/album/", target.port));
    h.until(|a| listed_on(a, "ftp://") && a.files().len() == 1, "album/ listed");
    // Changed on the server; the connections open closed, as after the server's idle time-out.
    tree.lock().unwrap().password = Some(new.into());
    h.app.rt.block_on(crate::ftp::disconnect("127.0.0.1".into(), target.port, "tester".into()));
    let sub = format!("{}sub/", h.app.dir);
    h.app.set_dir(sub.clone());
    h.until(|a| a.open_address.is_some() || !a.base.starts_with("ftp://"), "the answer about sub/");
    assert_eq!((h.app.base.starts_with("ftp://"), h.app.dir.clone()), (true, sub), "not on the server's folder entered: {:?}", h.app.error);
    let refused = h.app.open_address.as_ref().and_then(|f| f.refused.clone());
    assert!(refused.is_some(), "the password not asked again with the login refused said");
}

/// Audit 15/12 T.2, point 6: F5 on a folder of a server that now refuses it showed the server's
/// own words, «Permesso negato» with the path under it, not the sentence of the double click.
/// Piero, 15/12: «la stessa frase del doppio clic». Typed in the bar, it is a move as the double
/// click: back on the folder shown, the sentence in the bar.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn f5_on_a_server_folder_not_allowed_says_it_as_the_double_click() {
    if own_folder("audit_servers::f5_on_a_server_folder_not_allowed_says_it_as_the_double_click") {
        return;
    }
    use crate::audit_family_1::{fake_ftp, folder};
    let local = folder("t2-f5-local", &["a.png"]);
    let png = std::fs::read(local.join("a.png")).unwrap();
    let mut tree = fake_ftp::Tree::default();
    tree.folder("/album", &[("a.png", &png)]);
    tree.folder("/album/locked", &[("b.png", &png)]);
    tree.denied.insert("/album/locked".into());
    let (target, tree) = fake_ftp::start(tree);
    let mut h = Harness::start(&format!("ftp://tester:x@127.0.0.1:{}/album/", target.port));
    h.until(|a| listed_on(a, "ftp://") && a.files().len() == 1, "album/ listed");
    let album = h.app.dir.clone();
    // Typed in the bar.
    let ctx = h.ctx.clone();
    h.app.open_source(&ctx, &format!("ftp://tester@127.0.0.1:{}/album/locked/", target.port));
    h.frame(Vec::new());
    h.until(|a| !a.waiting() && a.listing_pending.is_empty(), "the answer about locked/");
    let said = h.app.i18n.fault(crate::fault::Kind::Denied, Some("locked"));
    assert_eq!((h.app.dir.clone(), h.app.error.clone()), (album.clone(), Some(said)), "typed: not back on album/ with the sentence of the double click");
    // F5 on album/, refused meanwhile.
    h.app.error = None;
    tree.lock().unwrap().denied.insert("/album".into());
    h.app.refresh();
    h.frame(Vec::new());
    h.until(|a| !a.waiting() && a.listing_pending.is_empty(), "the answer about album/");
    let said = h.app.i18n.fault(crate::fault::Kind::Denied, Some("album"));
    assert_eq!((h.app.dir.clone(), h.app.listings.get(&album).and_then(|r| r.as_ref().err().cloned())), (album, Some(said)), "F5: not said as the double click");
}

/// Audit 15/12 T.2, point 5: the certificate of an FTPS server changed while it is open (seen at
/// a new connection, as the user enters another of its folders). It went back to the home
/// folder, saying the server could not be reached, and the question never came. Piero, 15/12:
/// the question of a changed certificate, never trusted without it; no, back to the home folder
/// with the sentence of a certificate not confirmed; yes, the folder entered opens. The change is
/// made on this side: the certificate confirmed before, in `known_certs`, made another (made up),
/// which is what the client sees of a server whose certificate changed. With `trust` off, the
/// folder entered is one listed before (read twice: its listing and its reading again), the root.
/// With `f5`, F5 on the folder open instead (Piero, 15/12 evening: «come quando entro in una
/// cartella»).
fn certificate_changed_while_open(trust: bool, f5: bool) {
    let server = fake_ftps::start("secret");
    let mut h = asked(&album(&server, "secret"));
    answer(&mut h, true);
    h.until(|a| listed_on(a, "ftps://") && a.files().len() == 1, "album/ listed");
    if !trust {
        h.app.go_up();
        h.until(|a| listed_on(a, "ftps://") && a.dir.is_empty() && !a.waiting(), "the root listed");
        h.app.set_dir("album/".into());
        h.until(|a| listed_on(a, "ftps://") && a.files().len() == 1 && !a.waiting() && a.listing_pending.is_empty(), "album/ listed again");
    }
    let path = crate::settings::config_path("known_certs").unwrap();
    let confirmed = known_certs();
    let (key, new) = confirmed.trim().split_once(' ').expect("the certificate confirmed");
    // A made-up fingerprint, of no certificate.
    let made_up = "AA:01:MADE:UP";
    std::fs::write(&path, format!("{key} {made_up}\n")).unwrap();
    h.app.rt.block_on(crate::ftp::disconnect("127.0.0.1".into(), server.port, "tester".into()));
    let logins = server.logins().len();
    if f5 {
        h.app.refresh();
    } else {
        h.app.go_up();
    }
    h.until(|a| a.host_ask || !a.base.starts_with("ftps://"), "the question about the certificate");
    h.frame(Vec::new());
    let question = h.app.host_question.clone();
    assert!(h.app.host_ask && question.as_ref().is_some_and(crate::host_question::Question::changed), "not asked as a changed certificate: {:?} {:?}", h.app.base, h.app.error);
    assert_eq!(server.logins().len(), logins, "a login sent before the certificate was trusted");
    let (label, fingerprint) = question.unwrap().shown();
    assert_eq!(fingerprint, new, "the question does not show the certificate the server has now");
    answer(&mut h, trust);
    if trust {
        h.until(|a| listed_on(a, "ftps://") && a.dir.is_empty(), "the folder entered, after Trust");
        assert_eq!(known_certs(), format!("{key} {new}\n"), "the new certificate not trusted in place of the one before");
        return;
    }
    h.until(|a| !a.base.starts_with("ftps://"), "the home folder, after Cancel");
    let home = format!("{}{}", h.app.base, h.app.dir).trim_end_matches('/') == crate::navigation::home_or("/").trim_end_matches('/');
    assert!(home, "not the home folder: {}{}", h.app.base, h.app.dir);
    assert_eq!(h.app.error, Some(h.app.i18n.error("error-cert-unknown", &label)), "not said as a certificate not confirmed");
    // In the bar on screen, not only kept.
    h.keep_painted = true;
    h.frame(Vec::new());
    assert!(h.painted.iter().any(|(t, _)| t.contains(&label)), "the certificate not confirmed not in the bar");
    assert_eq!(known_certs(), format!("{key} {made_up}\n"), "a certificate trusted after Cancel");
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_ftps_certificate_changed_while_open_refused_goes_home() {
    if own_folder("audit_servers::an_ftps_certificate_changed_while_open_refused_goes_home") {
        return;
    }
    certificate_changed_while_open(false, false);
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_ftps_certificate_changed_while_open_trusted_opens() {
    if own_folder("audit_servers::an_ftps_certificate_changed_while_open_trusted_opens") {
        return;
    }
    certificate_changed_while_open(true, false);
}

/// The same, with F5 on the folder open: refused, back to the home folder too.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_ftps_certificate_changed_seen_with_f5_refused_goes_home() {
    if own_folder("audit_servers::an_ftps_certificate_changed_seen_with_f5_refused_goes_home") {
        return;
    }
    certificate_changed_while_open(false, true);
}
