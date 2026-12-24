use super::*;

/// A window on made-up items, not on the disk.
fn window(names: &[&str]) -> Window {
    Window::new("/".into(), names.iter().map(|n| (n.to_string(), Path::new("/").join(n))).collect(), names.len()).unwrap()
}

/// S2, S9: one file keeps its name, a folder or several items become an archive.
#[test]
fn the_name_it_opens_with() {
    assert_eq!(window(&["made/up/a.jpg"]).name, "a.jpg.age");
    assert_eq!(window(&["made/up/Trip/"]).name, "Trip.zip.age");
    assert_eq!(window(&["made/up/a.jpg", "made/up/b.jpg"]).name, "up.zip.age");
    // A photo alone, its sidecar with it (D263).
    let both = ["made/up/a.CR2", "made/up/a.xmp"].map(|n| (n.to_string(), Path::new("/").join(n)));
    assert_eq!(Window::new("/".into(), both.to_vec(), 1).unwrap().name, "a.zip.age");
}

/// The ending taken away comes back; what is not a name is refused.
#[test]
fn the_name_typed() {
    let mut w = window(&["made/up/a.jpg"]);
    for (typed, file) in [("b.jpg.age", Some("b.jpg.age")), ("b", Some("b.age")), ("b.AGE", Some("b.age")), ("", None), (".age", None), (" .age", None), ("x/b.age", None), ("..", Some("...age"))] {
        w.name = typed.into();
        assert_eq!(w.wanted(), file.map(|f| Path::new("/made/up").join(f)), "{typed:?}");
    }
    let mut w = window(&["made/up/Trip/"]);
    w.name = "Other".into();
    assert_eq!(w.wanted().unwrap(), Path::new("/made/up/Other.zip.age"));
}

/// It opens with Destroy chosen (S3) and goes on only with the same password twice, and once what
/// the disk can promise is known; the check cannot be skipped with Destroy (S14).
#[test]
fn what_it_needs() {
    let mut w = window(&["made/up/a.jpg"]);
    assert!(w.destroy && !w.skip_check);
    w.promise = Arc::default();
    assert!(!w.ready());
    (w.first, w.again) = ("made up".into(), "made u".into());
    w.promise.set(Promise::Flash).unwrap();
    assert!(!w.ready() && w.job().is_none(), "two passwords");
    w.again.push('p');
    assert!(w.ready());
    w.promise = Arc::default();
    assert!(!w.ready(), "destroyed before saying what the disk can promise");
    w.destroy = false;
    w.skip_check = true;
    assert!(w.ready());
    w.destroy = true;
    w.promise.set(Promise::Flash).unwrap();
    let job = w.job().unwrap();
    assert!(job.destroy && job.check, "the check skipped");
    assert!(w.first.is_empty() && w.again.is_empty(), "the password still in the fields");
}

/// The sidecars that stay are named, the first three of many.
#[test]
fn names_the_sidecars_that_stay() {
    let paths = |n: usize| (1..=n).map(|i| format!("d/made_up{i}.xmp")).collect::<Vec<_>>();
    for code in ["en", "it"] {
        let said = |n| crate::save_dialogs::plain(&super::staying(&crate::i18n::I18n::new(code), &paths(n)));
        assert!(said(1).starts_with("\"made_up1.xmp\" "), "{}", said(1));
        assert!(said(3).starts_with("\"made_up1.xmp\", \"made_up2.xmp\", \"made_up3.xmp\" "), "{}", said(3));
        assert!(said(5).starts_with("\"made_up1.xmp\", \"made_up2.xmp\", \"made_up3.xmp\", … ") && !said(5).contains("made_up4"), "{}", said(5));
    }
}
