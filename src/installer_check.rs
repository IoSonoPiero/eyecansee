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

/// `parts` are all in `text`, each after the one before.
fn in_order(text: &str, parts: &[&str]) {
    let mut rest = text;
    for part in parts {
        let at = rest.find(part).unwrap_or_else(|| panic!("{part} not where it belongs\n{text}"));
        rest = &rest[at + part.len()..];
    }
}

/// Audit 0.80.0 N57.2 (D494): the desktop icon deleted by the user came back at every update, Inno
/// Setup remembering that its box was ticked. Made only when the installation there already (in
/// this folder, for the same users) had not chosen it: the first time, or the box ticked now.
#[test]
fn an_update_does_not_make_the_desktop_icon_again() {
    let icon: Vec<&str> = section("Icons").into_iter().filter(|l| l.starts_with(r#"Name: "{autodesktop}"#)).collect();
    assert_eq!(icon, [r#"Name: "{autodesktop}\EyeCanSee"; Filename: "{app}\eyecansee.exe"; Tasks: desktopicon; Check: NewDesktopIcon"#]);
    assert!(section("Tasks").iter().any(|l| l.starts_with(r#"Name: "desktopicon";"#)));
    assert!(code_of("function NewDesktopIcon: Boolean;").contains("Result := BoxCleared or not HadDesktopIcon;"));
    // R18.2 (D597): installed again by hand with the icon deleted, its box came up ticked and did nothing. Without its tick,
    // once; ticked by the user then, the icon is made. Never when silent: a box asked for with /TASKS stays.
    in_order(code_of("procedure CurPageChanged(CurPageID: Integer);"), &[
        "if (CurPageID = wpSelectTasks) and not WizardSilent and not BoxCleared and",
        "ChoseDesktopIcon(ExpandConstant('{app}'))",
        r"not FileExists(ExpandConstant('{autodesktop}\EyeCanSee.lnk')) then",
        "BoxCleared := True;",
        "WizardSelectTasks('!desktopicon');",
    ]);
    let had = code_of("function ChoseDesktopIcon(App: String): Boolean;");
    in_order(had, &["Root := HKCU;\n  if IsAdminInstallMode then\n    Root := HKLM;", "(InstalledVersionIn(Root, App) <> '')", "'Inno Setup: Selected Tasks', Tasks)", "(Pos('desktopicon', Tasks) > 0)"]);
    // Before the uninstall key is written anew.
    in_order(code_of("procedure CurStepChanged(CurStep: TSetupStep);"), &["if CurStep = ssInstall then", "HadDesktopIcon := ChoseDesktopIcon(App);", "else if (CurStep = ssPostInstall)"]);
}

/// Audit 0.80.0 P30.4: uninstalled, the keys of each type stayed in the registry, empty. They go if
/// nothing is left in them, never with something of others inside; the types are those the
/// installer registered (`FileAssociations`, the same as "Open with": `default_app.rs`), read before
/// their key goes.
#[test]
fn empty_keys_go_with_the_program() {
    let step = code_of("procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);");
    in_order(step, &["CurUninstallStep = usUninstall then", r"RegGetValueNames(HKA, 'Software\EyeCanSee\Capabilities\FileAssociations', Types);", "CurUninstallStep = usPostUninstall then", "RemoveEmptyKeys;"]);
    let remove = code_of("procedure RemoveEmptyKeys;");
    in_order(remove, &[
        "if Copy(Types[I], 1, 1) = '.' then",
        r"Key := 'Software\Classes\' + Types[I];",
        r"RegDeleteKeyIfEmpty(HKA, Key + '\OpenWithProgids');",
        "RegDeleteKeyIfEmpty(HKA, Key);",
        r"Key := 'Software\Classes\SystemFileAssociations\' + Types[I];",
        r"RegDeleteKeyIfEmpty(HKA, Key + '\shell');",
        "RegDeleteKeyIfEmpty(HKA, Key);",
    ]);
    assert!(!ISS.contains("RegDeleteKeyIncludingSubkeys"), "a key with something in it");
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
/// is ours too. Never because of eyecansee.exe. Administrators own what gets the rights, whoever made
/// it, at every installation (audit 0.80.0 N57.1: only in an empty folder, before), and the rights
/// its maker gave by hand go (audit 8/12 C8.7; Windows 11 8/12): on the folder only once, as until
/// `Restrict` it has those of the folder above. One by one, never `/T`: what another user left in
/// the folder may be a link to a folder elsewhere.
#[test]
fn s2_in1_rights_only_on_what_is_ours() {
    let step = code_of("procedure CurStepChanged(CurStep: TSetupStep);");
    let decided = step.find("if CurStep = ssInstall then").expect("decided at ssInstall");
    let applied = step.find("else if (CurStep = ssPostInstall) and SetRights then").expect("applied after the files");
    let rule = &step[decided..applied];
    for part in ["Cleared := WasCleared(App);", "Own := FolderIsOurs(App);", "SetRights := IsAdminInstallMode and not UnderProgramFiles(App);"] {
        assert!(rule.contains(part), "{part}\n{rule}");
    }
    // The folder's own rights are set before those of its files, which take them from it: as soon as it is there, before
    // any file is copied, or whoever could write in it changed eyecansee.exe meanwhile (R19.1).
    let dirs: Vec<&str> = section("Dirs").into_iter().filter(|l| l.starts_with("Name:")).collect();
    assert_eq!(dirs, [r#"Name: "{app}"; Check: OwnToSecure; AfterInstall: SecureFolder"#]);
    assert!(code_of("function OwnToSecure: Boolean;").contains("Result := SetRights and Own;"));
    in_order(code_of("procedure SecureFolder;"), &["Owned := AdminsOwn(App);", "if Owned and not Cleared then\n    Cleared := Icacls(App, '/reset');", "Restrict(App, '(OI)(CI)');"]);
    in_order(&step[applied..], &["if Own and Cleared then\n      RegWriteStringValue(HKLM, ExpandConstant(UninstallKey), 'EyeCanSee: Cleared', '1');", "SecureOurFiles(App, Own);"]);
    in_order(code_of("function WasCleared(App: String): Boolean;"), &["(InstalledVersionIn(HKLM, App) <> '')", "RegQueryStringValue(HKLM, ExpandConstant(UninstallKey), 'EyeCanSee: Cleared', Value)", "(Value = '1')"]);
    let icacls = code_of("function Icacls(Target, Args: String): Boolean;");
    assert!(icacls.contains("Exec(ExpandConstant('{sys}\\icacls.exe'), '\"' + Target + '\" ' + Args,"), "{icacls}");
    let owner = code_of("function AdminsOwn(Target: String): Boolean;");
    assert!(owner.contains("Result := Icacls(Target, '/setowner *S-1-5-32-544');"), "{owner}");
    assert!(!ISS.lines().any(|l| l.contains("Icacls(") && l.contains(" /T")), "icacls /T");

    let restrict = code_of("procedure Restrict(Target, Flags: String);");
    let grants = "Icacls(Target, '/inheritance:r /grant:r *S-1-5-32-544:' + Flags + 'F *S-1-5-18:' + Flags + 'F *S-1-5-32-545:' + Flags + 'RX');";
    assert!(restrict.contains(grants), "{restrict}");
    let files = code_of("procedure SecureOurFiles(App: String; InOwnFolder: Boolean);");
    for part in [r"'\eyecansee.exe'", r"'\LICENSE.txt'", r"'\THIRD-PARTY-LICENSES.txt'", "ExpandConstant('{uninstallexe}')", "'.dat'", "'.msg'"] {
        assert!(files.contains(part), "{part}\n{files}");
    }
    assert!(!files.contains("(OI)") && !files.contains("(CI)"), "files only, nothing inherited: {files}");
    in_order(code_of("procedure SecureFile(Name: String; InOwnFolder: Boolean);"), &["AdminsOwn(Name);", "if InOwnFolder then\n    Icacls(Name, '/reset')\n  else\n    Restrict(Name, '');"]);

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

/// R19.1 (D599): in EyeCanSee's own folder, where an installation for all users was already, another user may have left a
/// library before the folder had its rights: Windows would load it into EyeCanSee, whoever opens it. EyeCanSee puts none
/// there: they are renamed, once ImageMagick's of 0.78.x are gone. Never in a folder of other programs.
#[test]
fn libraries_left_next_to_the_program_are_set_aside() {
    let step = code_of("procedure CurStepChanged(CurStep: TSetupStep);");
    in_order(step, &["if CurStep = ssInstall then", "WasHere := InstalledVersionIn(HKLM, App) <> '';", "else if (CurStep = ssPostInstall) and SetRights then", "if Own and WasHere then\n      SetLibrariesAside(App);"]);
    let aside = code_of("procedure SetLibrariesAside(App: String);");
    in_order(aside, &[r"FindFirst(App + '\*.dll', Find)", "(Find.Attributes and FILE_ATTRIBUTE_DIRECTORY) = 0", "'.old'", "while FileExists(Aside) or DirExists(Aside) do", "RenameFile("]);
    assert!(!aside.contains("DeleteFile"), "{aside}");
    assert!(section("Files").iter().all(|l| !l.contains(".dll")), "EyeCanSee puts a library next to itself: it would be renamed");
}

/// R19.2 (D598): for all users, outside Program Files, a folder that is a link stays of whoever made it, who can lead it
/// elsewhere afterwards: not installed there, and said, before anything is touched.
#[test]
fn not_for_all_users_in_a_folder_that_is_a_link() {
    let ask = code_of("function PrepareToInstall(var NeedsRestart: Boolean): String;");
    in_order(ask, &["if IsAdminInstallMode and not UnderProgramFiles(App) and IsLink(App) then", "Result := FmtMessage(CustomMessage('FolderIsALink'), [App]);", "if WizardSilent then", "SuppressibleMsgBox(Result, mbError,", "Exit;", "StillInUse("]);
    let link = code_of("function IsLink(Dir: String): Boolean;");
    // INVALID_FILE_ATTRIBUTES has every bit; FILE_ATTRIBUTE_REPARSE_POINT.
    assert!(link.contains("Result := (Attributes <> $FFFFFFFF) and ((Attributes and $400) <> 0);"), "{link}");
    assert!(ISS.contains("external 'GetFileAttributesW@kernel32.dll stdcall setuponly';"));
    for lang in ["en", "it"] {
        assert!(section("CustomMessages").iter().any(|l| l.starts_with(&format!("{lang}.FolderIsALink=")) && l.contains("%1")), "{lang}");
    }
}

/// ISCALT (D602, Piero, 31/12): for all users, not in a folder with files already in it, whose libraries Windows could
/// load into EyeCanSee: another folder is asked for where it is chosen; silent, no window of the installer's own, the
/// reason in its log and exit code 7 (`PrepareToInstall`). Never where EyeCanSee is installed already, whatever is there:
/// an update goes on without a question. Under Program Files, where only administrators write, EyeCanSee's own files
/// left there (a copy of the zip) are no reason.
#[test]
fn not_for_all_users_in_a_folder_with_other_files() {
    let others = code_of("function HasOtherFiles(App: String): Boolean;");
    in_order(others, &[
        "Result := IsAdminInstallMode and (CountIn(App, '*') > 0) and",
        "(InstalledVersionIn(HKLM, App) = '') and (InstalledVersionIn(HKCU, App) = '') and",
        "not (UnderProgramFiles(App) and HoldsOnly(App, OurNames + '|*.old'));",
    ]);
    let next = code_of("function NextButtonClick(CurPageID: Integer): Boolean;");
    in_order(next, &["Result := True;", "if (CurPageID = wpSelectDir) and not WizardSilent and HasOtherFiles(App) then", "MsgBox(FmtMessage(CustomMessage('FolderNotEmpty'), [App]), mbError, MB_OK);", "Result := False;"]);
    let ask = code_of("function PrepareToInstall(var NeedsRestart: Boolean): String;");
    in_order(ask, &["IsLink(App) then", "if HasOtherFiles(App) then\n  begin\n    Result := FmtMessage(CustomMessage('FolderNotEmpty'), [App]);\n    Log(Result);\n    Exit;\n  end;", "StillInUse("]);
    for lang in ["en", "it"] {
        assert!(section("CustomMessages").iter().any(|l| l.starts_with(&format!("{lang}.FolderNotEmpty=")) && l.contains("%1")), "{lang}");
    }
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
    let post = step.find("else if CurUninstallStep = usPostUninstall then\n  begin\n    RemovePdfBox;").unwrap_or_else(|| panic!("not after the files: {step}"));
    assert_eq!(step.matches("RemovePdfBox").count(), 1, "{step}");
    assert!(step.find("RemoveOwnIcons").is_some_and(|i| i < post), "{step}");
}

/// COMDIS (D551): uninstalled, the components went also to the zip copy that uses them. With the mark of
/// one that may still be there (`component::copies`), or in doubt, their folder is set aside before
/// anything is deleted, as the uninstaller of an older version deletes it whole, and put back at the end;
/// the box of the PDF engine, which that copy uses too, stays. One that has them open is asked to close.
#[test]
fn the_components_of_another_copy_stay() {
    let copies = include_str!("component/copies.rs");
    for (name, is) in [("MARK", ".copy-"), ("ASIDE", "-kept")] {
        assert!(copies.contains(&format!("const {name}: &str = \"{is}\";")), "{name}");
    }
    in_order(code_of("function ComponentsShared(Dir: String): Boolean;"), &[
        "Result := False;",
        r"FindFirst(Dir + '\.copy-*', Find)",
        "Exe := '';",
        "LoadStringsFromFile(",
        "Result := (Exe = '') or FileExists(Exe) or not DirExists(AddBackslash(ExtractFileDrive(Exe)));",
        "until Result or not FindNext(Find);",
        "FindClose(Find);",
    ]);
    in_order(code_of("procedure SetComponentsAside;"), &[
        "if not ComponentsShared(Components) then\n    Exit;",
        "while DirExists(Aside) do\n    Aside := Aside + '-kept';",
        "while not RenameFile(Components, Aside) do",
        "SetupMessage(msgUninstallAppRunningError), ['EyeCanSee']), mbError, MB_OKCANCEL, IDCANCEL) <> IDOK then\n      Abort;",
    ]);
    in_order(code_of("procedure PutComponentsBack;"), &["if Aside = '' then\n    Exit;", "RenameFile(Aside, Components)"]);
    in_order(code_of("procedure RemovePdfBox;"), &["if Aside <> '' then\n    Exit;", "DeleteAppContainerProfile("]);
    in_order(code_of("procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);"), &[
        "CurUninstallStep = usUninstall then\n  begin\n    SetComponentsAside;",
        "CurUninstallStep = usPostUninstall then",
        "PutComponentsBack;",
    ]);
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
