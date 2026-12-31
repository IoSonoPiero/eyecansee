//! Tests only: every test left out of `cargo test` (`#[ignore]`), EyeCanSee's and the PDF
//! engine's (`pdf-engine/`, audit 8/12 G.7), is named in `tools/ignored-tests.md`, which says
//! which of them run before each release (audit P.6).
//! Those ignored on one system only (`cfg_attr(windows, ignore = …)`) are not counted.

use std::path::Path;

/// The names of the tests marked `#[ignore]` in the files under `dir`.
fn ignored_in(dir: &Path, names: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            ignored_in(&path, names);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if !line.trim_start().starts_with("#[ignore") {
                    continue;
                }
                let name = lines[i + 1..].iter().take(5).find_map(|l| l.split("fn ").nth(1)).and_then(|rest| rest.split('(').next());
                names.push(name.unwrap_or_else(|| panic!("{}:{}: no test after #[ignore]", path.display(), i + 1)).to_string());
            }
        }
    }
}

/// The names of the list, one a line: "- `name` (where): why".
fn listed(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.strip_prefix("- `")?.split('`').next().map(str::to_owned)).collect()
}

#[test]
fn every_ignored_test_is_listed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut ignored = Vec::new();
    ignored_in(&root.join("src"), &mut ignored);
    ignored_in(&root.join("pdf-engine/src"), &mut ignored);
    ignored_in(&root.join("pdf-engine/tests"), &mut ignored);
    let list = listed(&std::fs::read_to_string(root.join("tools/ignored-tests.md")).unwrap());
    let missing: Vec<_> = ignored.iter().filter(|n| !list.contains(n)).collect();
    assert!(missing.is_empty(), "ignored tests not in tools/ignored-tests.md: {missing:?}");
    let gone: Vec<_> = list.iter().filter(|n| !ignored.contains(n)).collect();
    assert!(gone.is_empty(), "in tools/ignored-tests.md, no longer ignored tests: {gone:?}");
    assert!(ignored.len() > 100, "{} ignored tests found", ignored.len());
}
