//! Checks of the Windows installer's script (`tools/eyecansee.iss`), which only Windows builds:
//! what it removes and where, read from its text so that Linux catches a change too. The types it
//! registers are checked in `default_app.rs`.

const ISS: &str = include_str!("../tools/eyecansee.iss");

/// The lines of the section `name` (`[InstallDelete]`), up to the next section.
fn section(name: &str) -> Vec<&'static str> {
    let start = ISS.find(&format!("\n[{name}]")).unwrap_or_else(|| panic!("no [{name}]"));
    ISS[start + 1..].lines().skip(1).take_while(|l| !l.starts_with('[')).collect()
}

/// Audit 6/12 C.7: the installer removes 0.78.0's ImageMagick from its folder only when its own
/// exe is there: chosen by mistake, a folder of other programs keeps its `modules` and its
/// Microsoft runtime.
#[test]
fn c7_install_delete_only_in_its_own_folder() {
    let entries: Vec<&str> = section("InstallDelete").into_iter().filter(|l| l.starts_with("Type:")).collect();
    assert!(!entries.is_empty());
    for l in &entries {
        assert!(l.ends_with("; Check: OwnFolder"), "{l}");
    }
    let own = ISS.split("function OwnFolder: Boolean;").nth(1).expect("function OwnFolder").split("end;").next().unwrap();
    assert!(own.contains(r"Result := FileExists(ExpandConstant('{app}\eyecansee.exe'));"), "{own}");
}
