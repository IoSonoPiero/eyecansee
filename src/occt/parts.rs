//! The parts a STEP assembly has in other files, and whether the engine finds them (STEPAVV): it opens
//! the rest of the model without a word on those it does not. Their names are read here, in the text
//! of the file, as Open CASCADE reads them, and looked for where the engine looks
//! (`tools/occt/ecs_step_pieces.hpp`): in the folder of the file opened. In doubt nothing is said.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Said of an assembly opened without some of its parts (`Mesh::warnings`), and of a file made from it.
pub(crate) const MISSING: &str = "model-parts-missing";
pub(crate) const MISSING_SAVED: &str = "model-parts-missing-saved";

/// Whether the engine opens the STEP file `bytes` without some of its parts, or of the parts of these.
/// `file`: where it is on this computer; `None` for the copy of one from a phone or a server, with
/// nothing beside it.
pub(super) fn missing(bytes: &[u8], file: Option<&Path>) -> bool {
    let mut waiting = outside(bytes);
    let Some(folder) = file.and_then(Path::parent) else { return !waiting.is_empty() };
    let mut read = HashSet::new();
    while let Some(names) = waiting.pop() {
        let Some(part) = names.iter().find_map(|name| beside(folder, name)) else { return true };
        // ponytail: the parts of a part larger than this are not looked for, nothing said of them
        let small = std::fs::metadata(&part).is_ok_and(|m| m.len() <= 256 << 20);
        if small && !read.contains(&part) && let Ok(inside) = std::fs::read(&part) {
            waiting.extend(outside(&inside));
            read.insert(part);
        }
    }
    false
}

/// The file of `folder` that `name` says, as `EcsFolder::find` of the engine: not a link.
fn beside(folder: &Path, name: &str) -> Option<PathBuf> {
    let name = if name.contains(['/', '\\', ':']) { name_in(name)? } else { name };
    let file = folder.join(name);
    (!matches!(name, "." | "..") && std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file())).then_some(file)
}

/// The name a path gives, as `ecs_name_in` of the engine: the last one of a whole path, of Linux or of
/// Windows; of a relative one, only if it stays in the folder.
fn name_in(path: &str) -> Option<&str> {
    let drive = matches!(path.as_bytes(), [letter, b':', b'/' | b'\\', ..] if letter.is_ascii_alphabetic());
    let (server, linux) = (path.starts_with(r"\\"), path.starts_with('/'));
    let both = drive || server || cfg!(windows) && !linux;
    let mut names = path.split(|c| c == '/' || both && c == '\\');
    let last = names.next_back().filter(|n| !n.is_empty() && !n.contains(['\\', ':', '*', '?', '"', '<', '>', '|']))?;
    if !(drive || server || linux) {
        let depth = names.try_fold(0u32, |depth, name| match name {
            "." => Some(depth),
            ".." => depth.checked_sub(1),
            _ => Some(depth + 1),
        });
        depth.filter(|d| *d == 0)?;
    }
    Some(last)
}

/// The names of each part that the STEP file `bytes` says is in another file: a `DOCUMENT_FILE` whose
/// type is `geometry`, with the names it has in the four places the engine takes them from. Without any
/// name it is no part.
fn outside(bytes: &[u8]) -> Vec<Vec<String>> {
    const DOCUMENT: &[u8] = b"DOCUMENT_FILE";
    if !bytes.windows(DOCUMENT.len()).any(|w| w == DOCUMENT) {
        return Vec::new();
    }
    let (mut documents, mut shapes, mut sources, mut given) = (Vec::new(), HashSet::new(), HashMap::new(), Vec::new());
    for (number, kind, inside) in statements(bytes).filter_map(entity) {
        match kind {
            DOCUMENT => documents.push((number, values(inside))),
            b"DOCUMENT_TYPE" if values(inside).0.first().is_some_and(|t| t == "geometry") => _ = shapes.insert(number),
            b"EXTERNAL_SOURCE" => _ = sources.insert(number, values(inside).0),
            b"APPLIED_EXTERNAL_IDENTIFICATION_ASSIGNMENT" => given.push(values(inside)),
            _ => {}
        }
    }
    documents.retain(|(_, (_, leads))| leads.first().is_some_and(|t| shapes.contains(t)));
    let names = |(number, (own, _)): (u64, (Vec<String>, Vec<u64>))| {
        // After the name given: its role, its source, the documents it is given to.
        let given = given.iter().filter(|(_, leads)| leads.iter().skip(2).any(|to| *to == number));
        let given = given.flat_map(|(id, leads)| id.iter().take(1).chain(leads.get(1).and_then(|s| sources.get(s)).into_iter().flatten()));
        given.chain(own.iter().take(2)).filter(|name| !name.trim().is_empty()).cloned().collect::<Vec<_>>()
    };
    documents.into_iter().map(names).filter(|names| !names.is_empty()).collect()
}

/// The statements of a STEP file, up to each `;` outside its texts and its comments; what a comment
/// follows is left out.
fn statements(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let (mut start, mut text) = (at, false);
        while let Some(c) = bytes.get(at) {
            at += 1;
            match c {
                b'\'' => text = !text,
                b';' if !text => return Some(&bytes[start..at - 1]),
                b'/' if !text && bytes.get(at) == Some(&b'*') => {
                    at = bytes[at + 1..].windows(2).position(|w| w == b"*/").map_or(bytes.len(), |end| at + end + 3);
                    start = at;
                }
                _ => {}
            }
        }
        None
    })
}

/// The number, the kind and the rest of `#1=KIND(…)`.
fn entity(statement: &[u8]) -> Option<(u64, &[u8], &[u8])> {
    let (number, rest) = statement.trim_ascii().strip_prefix(b"#")?.split_at_checked(statement.trim_ascii().iter().position(|c| *c == b'=')? - 1)?;
    let open = rest.iter().position(|c| *c == b'(')?;
    Some((std::str::from_utf8(number.trim_ascii()).ok()?.parse().ok()?, rest[1..open].trim_ascii(), &rest[open..]))
}

/// The texts and the entities named in the brackets of an entity, in order.
fn values(inside: &[u8]) -> (Vec<String>, Vec<u64>) {
    let (mut texts, mut leads, mut at) = (Vec::new(), Vec::new(), 0);
    while let Some(c) = inside.get(at) {
        at += 1;
        if *c == b'#' {
            let digits = inside[at..].iter().take_while(|c| c.is_ascii_digit()).count();
            leads.extend(std::str::from_utf8(&inside[at..at + digits]).ok().and_then(|n| n.parse::<u64>().ok()));
        } else if *c == b'\'' {
            let mut raw = Vec::new();
            while let Some(c) = inside.get(at) {
                at += 1;
                // Written twice, it is one in the text.
                if *c == b'\'' && inside.get(at) != Some(&b'\'') {
                    break;
                }
                at += usize::from(*c == b'\'');
                raw.push(*c);
            }
            texts.push(plain(&String::from_utf8_lossy(&raw)));
        }
    }
    (texts, leads)
}

/// A text of a STEP file without its codes: `\\`, `\X\E9`, `\X2\00E9\X0\`, `\X4\…`, `\S\i`.
fn plain(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once('\\') {
        out += before;
        let code = |start: &str, digits: usize| {
            let (hex, end) = after.strip_prefix(start)?.split_once(r"\X0\")?;
            let units = hex.as_bytes().chunks(digits).map(|u| u32::from_str_radix(std::str::from_utf8(u).ok()?, 16).ok()).collect::<Option<Vec<_>>>()?;
            let utf16 = |u: Vec<u32>| String::from_utf16(&u.into_iter().map(|u| u as u16).collect::<Vec<_>>()).ok();
            Some((if digits == 4 { utf16(units)? } else { units.into_iter().map(char::from_u32).collect::<Option<String>>()? }, end))
        };
        let byte = || {
            let (hex, end) = after.strip_prefix(r"X\")?.split_at_checked(2)?;
            Some((char::from(u8::from_str_radix(hex, 16).ok()?).to_string(), end))
        };
        let high = || {
            let end = after.strip_prefix(r"S\")?;
            let c = end.chars().next().filter(char::is_ascii)?;
            Some((char::from(c as u8 + 128).to_string(), &end[1..]))
        };
        let twice = || Some((r"\".to_string(), after.strip_prefix('\\')?));
        let (read, end) = twice().or_else(|| code(r"X2\", 4)).or_else(|| code(r"X4\", 8)).or_else(byte).or_else(high).unwrap_or((r"\".to_string(), after));
        out += &read;
        rest = end;
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folders::Scratch;

    /// The text of a STEP file made up here, with no shape in it: an assembly of `parts`, each with its
    /// name as written in the file and the kind of its document.
    fn assembly(parts: &[(&str, &str)]) -> String {
        let mut data = String::from("#1=PRODUCT('made up; not a part','it''s','',(#2));\n");
        for (i, (name, kind)) in parts.iter().enumerate() {
            let n = 10 * (i + 1);
            data += &format!(
                "#{}=EXTERNAL_SOURCE(IDENTIFIER(''));\n#{}=DOCUMENT_FILE('{name}','','',#{},'',$) ;\n#{} = DOCUMENT_TYPE('{kind}');\n#{}=APPLIED_EXTERNAL_IDENTIFICATION_ASSIGNMENT('{name}',#3,#{n},(#{}));\n",
                n,
                n + 1,
                n + 2,
                n + 2,
                n + 3,
                n + 1
            );
        }
        format!("ISO-10303-21;\nHEADER;\n/* the author's own; made up */\nENDSEC;\nDATA;\n{data}ENDSEC;\nEND-ISO-10303-21;\n")
    }

    fn said(dir: &Path, parts: &[&str]) -> bool {
        let text = assembly(&parts.iter().map(|p| (*p, "geometry")).collect::<Vec<_>>());
        missing(text.as_bytes(), Some(&dir.join("model.stp")))
    }

    /// A part beside the file opened, by any name the engine finds it by, is not missing; one that is
    /// not there, or that the engine does not look for where it is, is.
    #[test]
    fn a_part_not_beside_the_file_is_missing() {
        let dir = Scratch::new("eyecansee-step-parts");
        std::fs::create_dir(dir.join("inner")).unwrap();
        for name in ["beside.stp", "perch\u{e9}.stp", "inner/inner.stp"] {
            std::fs::write(dir.join(name), assembly(&[])).unwrap();
        }
        let whole = dir.join("beside.stp").to_str().unwrap().replace('\\', "\\\\");
        for name in ["beside.stp", "./beside.stp", "inner/../beside.stp", "C:\\\\made-up\\\\beside.stp", "/made-up/beside.stp", &whole, "perch\u{e9}.stp", "perch\\X\\E9.stp", "perch\\X2\\00E9\\X0\\.stp", "perch\\S\\i.stp"] {
            assert!(!said(&dir, &[name]), "{name}");
        }
        for name in ["gone.stp", "inner.stp", "inner/inner.stp", "../beside.stp", "inner", "https://made.up/gone.stp"] {
            assert!(said(&dir, &[name]), "{name}");
        }
        assert!(said(&dir, &["beside.stp", "gone.stp"]), "one of two");
        // A copy, with nothing beside it.
        let text = assembly(&[("beside.stp", "geometry")]);
        assert!(missing(text.as_bytes(), None));
    }

    /// The name in any of its places is enough, as for the engine.
    #[test]
    fn a_part_by_any_of_its_names() {
        let dir = Scratch::new("eyecansee-step-parts-names");
        std::fs::write(dir.join("beside.stp"), "made up").unwrap();
        let text = |id: &str, source: &str, document: [&str; 2]| {
            format!(
                "DATA;#1=DOCUMENT_TYPE('geometry');#2=DOCUMENT_FILE('{}','{}','',#1,'',$);#3=EXTERNAL_SOURCE(IDENTIFIER('{source}'));#5=APPLIED_EXTERNAL_IDENTIFICATION_ASSIGNMENT('{id}',#4,#3,(#2));",
                document[0], document[1]
            )
        };
        for (i, [id, source, a, b]) in [["beside.stp", "", "", ""], ["", "beside.stp", "", ""], ["", "", "beside.stp", ""], ["gone.stp", "", "", "beside.stp"]].into_iter().enumerate() {
            assert!(!missing(text(id, source, [a, b]).as_bytes(), Some(&dir.join("model.stp"))), "{i}");
        }
        assert!(missing(text("gone.stp", "", ["", "gone.stp"]).as_bytes(), Some(&dir.join("model.stp"))));
    }

    /// The part of a part: looked for in the same folder. A file among its own parts ends.
    #[test]
    fn the_parts_of_a_part() {
        let dir = Scratch::new("eyecansee-step-parts-inside");
        let parts = |names: &[&str]| assembly(&names.iter().map(|n| (*n, "geometry")).collect::<Vec<_>>());
        std::fs::write(dir.join("model.stp"), parts(&["a.stp"])).unwrap();
        std::fs::write(dir.join("a.stp"), parts(&["b.stp", "model.stp"])).unwrap();
        assert!(said(&dir, &["a.stp"]), "b.stp is not there");
        std::fs::write(dir.join("b.stp"), parts(&["a.stp"])).unwrap();
        assert!(!said(&dir, &["a.stp"]));
    }

    /// Nothing said of a model in one file, of a document that is no part of the model (a drawing, a
    /// standard), of one with no name, of a text that is no STEP file or is cut.
    #[test]
    fn nothing_else_is_missing() {
        let of = |text: &str| missing(text.as_bytes(), None);
        assert!(!of(&assembly(&[])));
        assert!(!of(&assembly(&[("made-up.pdf", "configuration controlled document version")])));
        assert!(!of(&assembly(&[("", "geometry"), (" ", "geometry")])));
        assert!(!of("DOCUMENT_FILE") && !of("DATA;#1=DOCUMENT_FILE('a.stp") && !of("DATA;#=DOCUMENT_FILE(;#x=DOCUMENT_TYPE('geometry');'"));
    }

    /// The viewer says it of the assembly, Save as… and Export of the new file, in both languages;
    /// nothing for a thumbnail.
    #[cfg(target_os = "linux")]
    #[test]
    fn said_when_it_opens() {
        use crate::i18n::I18n;
        use crate::occt_engine::Use;
        let dir = Scratch::new("eyecansee-step-parts-said");
        // The pretend engine gives one triangle for any model (as `the_engines_model_is_the_viewers`),
        // from a shell script beside it: the model itself is the STEP file.
        let program = crate::occt::tests::fake(&dir);
        let triangle = "echo 'eyecansee-occt-engine 1'\nprintf 'ok 3 1 0\\n'\n\
            printf '\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000'\n\
            printf '\\000\\000\\200\\077\\000\\000\\000\\000\\000\\000\\000\\000'\n\
            printf '\\000\\000\\000\\000\\000\\000\\200\\077\\000\\000\\000\\000'\n\
            printf '\\000\\000\\000\\000\\001\\000\\000\\000\\002\\000\\000\\000'\nexit 0\n";
        let read = |use_, part: &str| {
            let text = format!("{triangle}{}", assembly(&[(part, "geometry")]));
            std::fs::write(dir.join("model.stp"), &text).unwrap();
            crate::occt::from_file_as(Some(dir.join("model.stp")), use_, || crate::occt::read_with(Some(program.clone()), use_, std::time::Duration::from_secs(60), text.as_bytes(), "model.stp")).unwrap().warnings
        };
        std::fs::write(dir.join("beside.stp"), assembly(&[])).unwrap();
        assert_eq!(read(Use::Viewer, "beside.stp"), Vec::<&str>::new());
        assert_eq!(read(Use::Viewer, "gone.stp"), [MISSING]);
        assert_eq!(read(Use::Batch, "gone.stp"), [MISSING]);
        assert_eq!(read(Use::Thumbnail, "gone.stp"), Vec::<&str>::new());
        for (lang, viewer, saved) in [
            ("en", "Some parts of the assembly are missing: they are in other files, which could not be opened", "a.stp: some parts of the assembly are in other files, which could not be opened; the new file does not have them"),
            ("it", "Mancano alcuni pezzi dell'assieme: sono in altri file, che non si sono potuti aprire", "a.stp: alcuni pezzi dell'assieme sono in altri file, che non si sono potuti aprire; il file nuovo non li contiene"),
        ] {
            let i18n = I18n::new(lang);
            assert_eq!(i18n.t(MISSING), viewer);
            assert_eq!(crate::model::saved_lines(&i18n, "a.stp", &[MISSING]), [saved]);
        }
        // At the end of an export.
        let mut s = crate::model_view::ExportSaid::default();
        s.start(1);
        s.lost("d/a.stp", &[MISSING]);
        let said = s.done(None, None).expect("nothing said of the export");
        for (lang, text) in [
            ("en", "1 model exported without some of its parts\n- a.stp\n\nThey are in other files, which could not be opened."),
            ("it", "1 modello esportato senza alcuni dei suoi pezzi\n- a.stp\n\nSono in altri file, che non si sono potuti aprire."),
        ] {
            let notice = crate::model_view::export_notice(&I18n::new(lang), &said, 1, None).unwrap();
            assert!(crate::save_dialogs::plain(&notice.text).contains(text), "{lang}: {}", notice.text);
        }
    }
}
