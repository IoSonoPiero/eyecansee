//! Checks of the Windows installer's script (`tools/eyecansee.iss`), which only Windows builds:
//! what it removes and where, read from its text so that Linux catches a change too. The types it
//! registers are checked in `default_app.rs`. What the script does on Windows is tried by the
//! "Installer test" steps of `.github/workflows/release.yml`.

const ISS: &str = include_str!("../tools/eyecansee.iss");

/// The lines of the section `name` (`[InstallDelete]`), up to the next section.
fn section(name: &str) -> Vec<&'static str> {
    let start = ISS.find(&format!("\n[{name}]")).unwrap_or_else(|| panic!("no [{name}]"));
    ISS[start + 1..].lines().skip(1).take_while(|l| !l.starts_with('[')).collect()
}

/// The body of the `[Code]` function or procedure whose first line is `head`, up to its `end;`.
fn code_of(head: &str) -> &'static str {
    ISS.split(head).nth(1).unwrap_or_else(|| panic!("no {head}")).split("\nend;").next().unwrap()
}

/// The installer's own file says EyeCanSee and its version in its properties: without the line, Inno
/// Setup writes 0.0.0.0. It takes numbers and dots only, and release.yml passes `VERSION`.
#[test]
fn the_installer_file_has_its_version() {
    let setup = section("Setup");
    for line in ["VersionInfoVersion={#AppVersion}", "VersionInfoProductName=EyeCanSee"] {
        assert!(setup.contains(&line), "{line}");
    }
    let version = include_str!("../VERSION").trim();
    assert!(version.split('.').all(|n| n.parse::<u16>().is_ok()), "{version}");
}

/// Audit 6/12 C.7 and IN1 (Piero, 7/12): the installer removes the ImageMagick that the
/// installers of 0.27.0-0.78.x put next to the exe only where one of them installed it (the
/// uninstall key of EyeCanSee names this folder and one of those versions), at the first
/// installation and at every update. Never because eyecansee.exe is there: from the second
/// installation on, a folder of other programs holds it too (seen in the Windows VM on 7/12,
/// their `modules\x.txt` and `vcruntime140.dll` went). Never a whole folder: in `modules` only
/// ImageMagick's coders and filters, then the folders if they are left empty.
#[test]
fn in1_old_imagemagick_only_where_our_installer_put_it() {
    let entries: Vec<&str> = section("InstallDelete").into_iter().filter(|l| l.starts_with("Type:")).collect();
    assert!(!entries.is_empty());
    for l in &entries {
        assert!(l.ends_with("; Check: OldMagick"), "{l}");
        assert!(!l.starts_with("Type: filesandordirs"), "{l}");
    }
    let at = |kind: &str, name: &str| {
        entries.iter().position(|l| l.starts_with(&format!("Type: {kind}; Name: \"{{app}}\\{name}\";"))).unwrap_or_else(|| panic!("{kind} {name}"))
    };
    let coders = at("files", r"modules\coders\IM_MOD_RL_*.dll");
    let filters = at("files", r"modules\filters\FILTER_*.dll");
    let (coders_dir, filters_dir, modules) = (at("dirifempty", r"modules\coders"), at("dirifempty", r"modules\filters"), at("dirifempty", "modules"));
    assert!(coders < coders_dir && filters < filters_dir && coders_dir < modules && filters_dir < modules, "files, then the folders left empty");
    assert!(!ISS.contains(r"FileExists(ExpandConstant('{app}\eyecansee.exe'))"), "eyecansee.exe alone decides nothing");

    let old = code_of("function OldMagick: Boolean;");
    assert!(old.contains("Result := OldMagickHere;"), "{old}");
    let found = code_of("function InstalledVersionIn(Root: Integer; Dir: String): String;");
    for part in ["'Inno Setup: App Path'", "'DisplayVersion'", "CompareText(RemoveBackslashUnlessRoot(Path), RemoveBackslashUnlessRoot(Dir)) = 0"] {
        assert!(found.contains(part), "{part}\n{found}");
    }
    assert!(ISS.contains(r#"UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#SetupSetting("AppId")}_is1';"#));
    let carried = code_of("function CarriedMagick(Version: String): Boolean;");
    assert!(carried.contains("Result := (Minor >= 27) and (Minor <= 78);"), "{carried}");
    let step = code_of("procedure CurStepChanged(CurStep: TSetupStep);");
    let decided = &step[step.find("if CurStep = ssInstall then").expect("decided at ssInstall")..];
    assert!(decided.contains("OldMagickHere := CarriedMagick(InstalledVersionIn(HKLM, App)) or CarriedMagick(InstalledVersionIn(HKCU, App));"), "{step}");
}

/// Audit 6/12 S.2 and IN1 (Piero, 7/12): installed for all users outside Program Files, a folder
/// of EyeCanSee's own gets the rights of Program Files (administrators and SYSTEM change it, the
/// users read and run it), at the first installation and at the updates; in a folder of other
/// programs only EyeCanSee's files get them, and the folder and the rest stay as they were.
/// Whose the folder is: recorded by the installation that found it (`OwnFolder` in the uninstall
/// key); a folder not there yet is ours; after an older installer that recorded nothing, only a
/// folder with nothing but what EyeCanSee's installers put there; an empty folder already there
/// is ours too, and administrators own it first, without the rights its maker gave (audit 8/12 C8.7;
/// Windows 11 8/12). Never because of eyecansee.exe.
#[test]
fn s2_in1_rights_only_on_what_is_ours() {
    let step = code_of("procedure CurStepChanged(CurStep: TSetupStep);");
    let decided = step.find("if CurStep = ssInstall then").expect("decided at ssInstall");
    let applied = step.find("else if (CurStep = ssPostInstall) and SetRights then").expect("applied after the files");
    let rule = &step[decided..applied];
    for part in ["WasEmpty := DirExists(App) and (CountIn(App, '*') = 0);", "Own := FolderIsOurs(App);", "SetRights := IsAdminInstallMode and not UnderProgramFiles(App);"] {
        assert!(rule.contains(part), "{part}\n{rule}");
    }
    let apply = &step[applied..];
    let own = ["if Own then\n    begin", "if WasEmpty then\n        AdminsOwn(App);", "Restrict(App, '(OI)(CI)');\n    end\n    else\n      RestrictOurFiles(App);"];
    let at: Vec<usize> = own.iter().map(|p| apply.find(p).unwrap_or_else(|| panic!("{p}\n{apply}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{apply}");
    let owner = code_of("procedure AdminsOwn(Target: String);");
    let take = ["'\" /setowner *S-1-5-32-544 /T'", "'\" /reset /T'"];
    let at: Vec<usize> = take.iter().map(|p| owner.find(p).unwrap_or_else(|| panic!("{p}\n{owner}"))).collect();
    assert!(at[0] < at[1], "the owner first, then the rights its maker gave gone: {owner}");

    let restrict = code_of("procedure Restrict(Target, Flags: String);");
    let icacls = "Exec(ExpandConstant('{sys}\\icacls.exe'), '\"' + Target + '\" /inheritance:r /grant:r *S-1-5-32-544:' + Flags + 'F *S-1-5-18:' + Flags + 'F *S-1-5-32-545:' + Flags + 'RX'";
    assert!(restrict.contains(icacls), "{restrict}");
    let files = code_of("procedure RestrictOurFiles(App: String);");
    for part in [r"'\eyecansee.exe'", r"'\LICENSE.txt'", r"'\THIRD-PARTY-LICENSES.txt'", "ExpandConstant('{uninstallexe}')", "'.dat'", "'.msg'"] {
        assert!(files.contains(part), "{part}\n{files}");
    }
    assert!(!files.contains("(OI)") && !files.contains("(CI)"), "files only, nothing inherited: {files}");

    let ours = code_of("function FolderIsOurs(App: String): Boolean;");
    let order = ["GetPreviousData('OwnFolder', '')", "Result := Recorded = '1'", "else if not DirExists(App) then\n    Result := True", "HoldsOnly(App, Names)", "else if CountIn(App, '*') = 0 then\n    Result := True", "Result := False;"];
    let at: Vec<usize> = order.iter().map(|p| ours.find(p).unwrap_or_else(|| panic!("{p}\n{ours}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{ours}");
    assert!(!ours.contains("eyecansee.exe'"), "{ours}");
    assert!(ISS.contains("OurNames = 'eyecansee.exe|LICENSE.txt|THIRD-PARTY-LICENSES.txt|unins000.exe|unins000.dat|unins000.msg';"));
    let record = code_of("procedure RegisterPreviousData(PreviousDataKey: Integer);");
    assert!(record.contains("SetPreviousData(PreviousDataKey, 'OwnFolder', Value);"), "{record}");

    let pf = code_of("function UnderProgramFiles(Dir: String): Boolean;");
    assert!(pf.contains("{commonpf64}") && pf.contains("{commonpf32}"), "{pf}");
}

/// REC (#396; the chat, 21/12, on w80rec's proposal): the uninstaller takes away the profile of the
/// PDF engine's box (an AppContainer: a folder in `%LOCALAPPDATA%\Packages` and a key in HKCU),
/// with `DeleteAppContainerProfile` and the box's name in `src/pdf_engine/appcontainer.rs`, after
/// the files; loaded only when called, its error caught and only logged, so that it never stops
/// uninstalling. The zip and the Store have no uninstaller of ours.
#[test]
fn rec_the_pdf_engine_box_goes_with_the_program() {
    let name = include_str!("pdf_engine/appcontainer.rs").split("pub(super) const NAME: &str = \"").nth(1).and_then(|s| s.split('"').next()).expect("no NAME in appcontainer.rs");
    assert_eq!(name, "EyeCanSee.PdfEngine");
    assert!(ISS.contains("function DeleteAppContainerProfile(Name: String): Integer;\n  external 'DeleteAppContainerProfile@userenv.dll stdcall delayload uninstallonly';"));
    let remove = code_of("procedure RemovePdfBox;");
    // The call inside try, the error only logged: each part after the one before.
    let mut rest = remove;
    for part in ["try", &format!("DeleteAppContainerProfile('{name}');"), "except", "Log(", "end;"] {
        let at = rest.find(part).unwrap_or_else(|| panic!("{part} not where it belongs\n{remove}"));
        rest = &rest[at + part.len()..];
    }
    assert!(!remove.contains("MsgBox") && !remove.contains("RaiseException") && !remove.contains("Abort"), "{remove}");
    let step = code_of("procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);");
    let post = step.find("else if CurUninstallStep = usPostUninstall then\n    RemovePdfBox;").unwrap_or_else(|| panic!("not after the files: {step}"));
    assert_eq!(step.matches("RemovePdfBox").count(), 1, "{step}");
    assert!(step.find("RemoveOwnIcons").is_some_and(|i| i < post), "{step}");
}

/// Uninstalled with the program open, eyecansee.exe stayed, with exit code 0 (Windows 11, 21/12): the
/// uninstaller asks first to close it, with Inno Setup's own check and words, before it removes
/// anything. In the uninstaller only: `AppMutex` stops the installer too, which asks on its own.
#[test]
fn the_uninstaller_asks_to_close_the_program() {
    let name = include_str!("update/running.rs").split("const NAME: &str = \"").nth(1).and_then(|s| s.split('"').next()).expect("no NAME in running.rs");
    let ask = code_of("procedure CloseFirst;");
    assert!(ask.contains(&format!("while CheckForMutexes('{name}') do")), "{ask}");
    assert!(ask.contains("SuppressibleMsgBox(FmtMessage(SetupMessage(msgUninstallAppRunningError), ['EyeCanSee']), mbError, MB_OKCANCEL, IDCANCEL) <> IDOK then\n      Abort;"), "{ask}");
    let step = code_of("procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);");
    assert!(step.contains("if CurUninstallStep = usAppMutexCheck then\n    CloseFirst\n  else if CurUninstallStep = usUninstall then"), "{step}");
    assert!(!section("Setup").iter().any(|l| l.starts_with("AppMutex")), "the installer asks on its own");
}

/// Installed over an open EyeCanSee nothing was installed, Inno Setup's `CloseApplications` having
/// failed to close it (Windows 11, 21/12): the installer asks first to close it, with Inno Setup's own
/// words, before it touches anything. It looks at eyecansee.exe in use, not at the mutex, which
/// 0.79.0 and before do not make; only a sharing violation counts, not a file without rights. An
/// update starts it as EyeCanSee closes: silent, it waits a moment before giving up, and the message
/// goes above every window (`MB_TOPMOST`: it came up behind EyeCanSee, Windows 11, 22/12). Suppressed or
/// cancelled, it stops with exit code 7. Never closed by force: a job or a drawing would be lost.
#[test]
fn the_installer_asks_to_close_the_program() {
    let ask = code_of("function PrepareToInstall(var NeedsRestart: Boolean): String;");
    let order = [
        "Result := '';",
        r"Exe := ExpandConstant('{app}\eyecansee.exe');",
        "Buttons := MB_OKCANCEL;",
        "if WizardSilent then\n  begin\n    Tenths := 50;\n    Buttons := MB_OKCANCEL or $40000;\n  end;",
        "while (Result = '') and StillInUse(Exe, Tenths) do",
        "SuppressibleMsgBox(FmtMessage(SetupMessage(msgSetupAppRunningError), ['EyeCanSee']), mbError, Buttons, IDCANCEL) <> IDOK then\n      Result := SetupMessage(msgSetupAborted);",
    ];
    let mut rest = ask;
    for part in order {
        let at = rest.find(part).unwrap_or_else(|| panic!("{part} not where it belongs\n{ask}"));
        rest = &rest[at + part.len()..];
    }
    let used = code_of("function InUse(FileName: String): Boolean;");
    assert!(used.contains("Result := DLLGetLastError = 32") && used.contains("CloseOpened(Handle);"), "{used}");
    let still = code_of("function StillInUse(FileName: String; Tenths: Integer): Boolean;");
    assert!(still.contains("while Result and (Tenths > 0) do") && still.contains("Sleep(100);"), "{still}");
    assert!(!section("Setup").iter().any(|l| l.starts_with("ForceCloseApplications") || l.starts_with("CloseApplications=force")), "closed by force");
}
