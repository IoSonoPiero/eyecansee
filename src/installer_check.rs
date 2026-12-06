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

/// Audit 6/12 S.2: installed for all users outside Program Files, the program folder gets the
/// rights of Program Files (administrators and SYSTEM change it, the users read and run it),
/// decided before anything is put in it; never a folder of other programs.
#[test]
fn s2_folder_for_all_users_locked_outside_program_files() {
    let code = ISS.split("procedure CurStepChanged(CurStep: TSetupStep);").nth(1).expect("CurStepChanged").split("\nend;").next().unwrap();
    let decided = code.find("if CurStep = ssInstall then").expect("decided at ssInstall");
    let rule = &code[decided..code.find("else if (CurStep = ssPostInstall) and LockFolder then").expect("applied after the files")];
    for part in ["IsAdminInstallMode", "not UnderProgramFiles(App)", "not DirExists(App) or FileExists(App + '\\eyecansee.exe')"] {
        assert!(rule.contains(part), "{part}\n{rule}");
    }
    let icacls = "Exec(ExpandConstant('{sys}\\icacls.exe'), '\"' + App + '\" /inheritance:r /grant:r *S-1-5-32-544:(OI)(CI)F *S-1-5-18:(OI)(CI)F *S-1-5-32-545:(OI)(CI)RX'";
    assert!(code.contains(icacls), "{code}");
    let pf = ISS.split("function UnderProgramFiles(Dir: String): Boolean;").nth(1).expect("UnderProgramFiles").split("\nend;").next().unwrap();
    assert!(pf.contains("{commonpf64}") && pf.contains("{commonpf32}"), "{pf}");
}
