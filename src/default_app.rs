//! EyeCanSee as the default app on Windows (#325). Windows lets only the user choose the app that
//! opens a type of file: EyeCanSee registers itself with the types it opens (the installer, the
//! Store package, the test copy's script) and opens the Windows page where the user chooses.

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    /// The value of `Name: "…"` in a line of an Inno Setup section.
    fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
        let start = line.find(&format!("{name}: \""))? + name.len() + 3;
        line[start..].split('"').next()
    }

    /// The extensions of the lines whose key is `prefix` + extension + `suffix`, each with the
    /// value the test reads (`ValueName` or `ValueData`), from the installer's [Registry].
    fn keys(iss: &str, prefix: &str, suffix: &str, value: &str) -> BTreeMap<String, String> {
        iss.lines()
            .filter_map(|l| {
                let key = field(l, "Subkey")?.strip_prefix(prefix)?.strip_suffix(suffix)?;
                Some((key.to_string(), field(l, value).unwrap_or_default().to_string()))
            })
            .collect()
    }

    /// Every type in "Open with" is also in the capabilities that put EyeCanSee in Default apps,
    /// with the same ProgID, and has "Open with EyeCanSee" in the right-click menu; the Store
    /// package reads the same list (`tools/msix.ps1`).
    #[test]
    fn installer_registers_every_type() {
        let iss = include_str!("../tools/eyecansee.iss");
        let open_with = keys(iss, r"Software\Classes\.", r"\OpenWithProgids", "ValueName");
        assert_eq!(open_with.len(), 73, "the types of Open with");
        let caps: BTreeMap<String, String> = iss
            .lines()
            .filter(|l| field(l, "Subkey") == Some(r"Software\EyeCanSee\Capabilities\FileAssociations"))
            .map(|l| (field(l, "ValueName").unwrap().trim_start_matches('.').to_string(), field(l, "ValueData").unwrap().to_string()))
            .collect();
        assert_eq!(caps, open_with, "Capabilities\\FileAssociations");
        let verbs = keys(iss, r"Software\Classes\SystemFileAssociations\.", r"\shell\EyeCanSee\command", "ValueData");
        assert_eq!(verbs.keys().collect::<Vec<_>>(), open_with.keys().collect::<Vec<_>>(), "the verb");
        // Each verb starts the installed exe with the file: the two ProgIDs' "open" and the verbs.
        let command = r#"ValueData: """{app}\eyecansee.exe"" ""%1""""#;
        assert_eq!(iss.lines().filter(|l| l.contains(r#"\command"; "#) && l.contains(command)).count(), 2 + verbs.len(), "{command}");
        assert!(iss.contains(r#"Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "EyeCanSee"; ValueData: "Software\EyeCanSee\Capabilities"; Flags: uninsdeletevalue"#));
    }
}
