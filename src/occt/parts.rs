//! The parts a STEP assembly has in other files, and whether the engine finds them (STEPAVV): it opens
//! the rest of the model without a word on those it does not. Their names are read here, in the text
//! of the file, as Open CASCADE reads them, and looked for where the engine looks
//! (`tools/occt/ecs_step_pieces.hpp`): in the folder of the file opened. In doubt nothing is said.

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::Temp;
use crate::model::Sibling;
use crate::occt_engine::{STOPPED, no_copy, stop_asked};

/// Said of an assembly opened without some of its parts (`Mesh::warnings`), and of a file made from it.
pub(crate) const MISSING: &str = "model-parts-missing";
pub(crate) const MISSING_SAVED: &str = "model-parts-missing-saved";

/// The most names of parts asked of a phone or a server for one assembly, and how deep its parts may
/// have parts of their own: past them it opens with those it has. Their weight: `loader::siblings`.
const PARTS: usize = 1000;
const LEVELS: usize = 32;

/// The assembly `bytes` of a phone or a server, the file `name`, whose `parts` are in other files
/// (`outside`): copied in a new folder with them, and with the parts of these, as `sibling` reads them from
/// its folder. Where the copy is, and the folder. A part that is not read is missing there too.
pub(super) fn gather(bytes: &[u8], name: &str, parts: Vec<Vec<String>>, sibling: Sibling) -> Result<(PathBuf, Temp), String> {
    let folder = Temp(crate::temp_file::create_folder(&super::temp_prefix()).map_err(|e| no_copy(&e))?);
    // Its own name, for a part that names it.
    let own = Some(crate::source::name(name)).filter(|own| can_be_written(own)).unwrap_or("model.step");
    let file = folder.0.join(own);
    copied(&file, bytes).map_err(|e| no_copy(&e))?;
    let mut there = HashMap::from([(own.to_string(), true)]);
    let mut level = parts;
    for _ in 0..LEVELS {
        let mut inside = Vec::new();
        for names in &level {
            for name in names.iter().filter_map(|name| alone(name)).filter(|name| can_be_written(name)) {
                if !there.contains_key(name) {
                    if stop_asked() {
                        return Err(STOPPED.into());
                    }
                    if there.len() > PARTS {
                        log!("occt engine: more than {PARTS} parts, the others not read: {own}");
                        return Ok((file, folder));
                    }
                    // `sibling` takes a name as a glTF writes it.
                    let part = sibling(&name.replace('%', "%25"));
                    let written = part.as_ref().map(|part| copied(&folder.0.join(name), part));
                    if let Some(Err(e)) = &written {
                        log!("occt engine: no copy of a part: {e}");
                        if matches!(e.kind(), ErrorKind::StorageFull | ErrorKind::QuotaExceeded) {
                            return Ok((file, folder));
                        }
                    }
                    let written = written.is_some_and(|w| w.is_ok());
                    inside.extend(part.filter(|_| written).map(|part| outside(&part)).unwrap_or_default());
                    there.insert(name.to_string(), written);
                }
                if there[name] {
                    break;
                }
            }
        }
        if inside.is_empty() {
            break;
        }
        level = inside;
    }
    Ok((file, folder))
}

/// Whether a name read in a file can be that of a new file here, in the folder it is joined to.
fn can_be_written(name: &str) -> bool {
    crate::source::safe_name(name) && crate::source::new_name_fits(cfg!(windows), name)
}

/// The new file `path` with `bytes`, which only the user can read; nothing of one not written whole, which
/// the engine would take for the part.
fn copied(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = crate::temp_file::new_private(path)?;
    std::io::Write::write_all(&mut file, bytes).inspect_err(|_| _ = std::fs::remove_file(path))
}

/// Whether the engine opens the STEP file `bytes`, which is `file` on this computer, without some of its
/// parts, or of the parts of these.
pub(super) fn missing(bytes: &[u8], file: &Path) -> bool {
    let mut waiting = outside(bytes);
    let folder = file.parent().unwrap_or(Path::new(""));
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
    let file = folder.join(alone(name)?);
    std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file()).then_some(file)
}

/// The name, in the folder of the assembly, that `name` says, as written in it: itself, or from a path.
fn alone(name: &str) -> Option<&str> {
    let name = if name.contains(['/', '\\', ':']) { name_in(name)? } else { name };
    (!matches!(name, "." | "..")).then_some(name)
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
pub(super) fn outside(bytes: &[u8]) -> Vec<Vec<String>> {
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
        missing(text.as_bytes(), &dir.join("model.stp"))
    }

    /// `assembly` of parts of the model, the texts of a pretend phone's or server's files.
    fn of(parts: &[&str]) -> String {
        assembly(&parts.iter().map(|p| (*p, "geometry")).collect::<Vec<_>>())
    }

    /// The names in a folder, in order.
    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// STEPPEZZI: the parts of an assembly from a phone or a server, and the parts of these, are beside its
    /// copy, each read once, also where one names another that names it back; the names as a
    /// glTF writes them for what reads them. Only the user can read them, and they go with the copy.
    #[test]
    fn the_parts_come_with_the_copy() {
        let files = HashMap::from([("a 50%.stp", of(&["b.stp", "model.stp"])), ("b.stp", of(&["a 50%.stp", "gone.stp"]))]);
        let asked = std::cell::RefCell::new(Vec::new());
        let sibling = |name: &str| {
            asked.borrow_mut().push(name.to_string());
            files.get(crate::model::percent_decoded(name)?.as_str()).map(|text| text.clone().into_bytes())
        };
        let model = of(&["a 50%.stp", "b.stp"]);
        let (file, folder) = gather(model.as_bytes(), "made/up/model.stp", outside(model.as_bytes()), &sibling).unwrap();
        assert_eq!(*asked.borrow(), ["a 50%25.stp", "b.stp", "gone.stp"]);
        assert_eq!(file, folder.0.join("model.stp"));
        assert_eq!(names_in(&folder.0), ["a 50%.stp", "b.stp", "model.stp"]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), model);
        assert_eq!(std::fs::read_to_string(folder.0.join("b.stp")).unwrap(), files["b.stp"]);
        assert!(missing(model.as_bytes(), &file), "gone.stp is not there");
        #[cfg(unix)]
        for path in [&folder.0, &file, &folder.0.join("b.stp")] {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o077, 0, "{}", path.display());
        }
        let at = folder.0.clone();
        drop(folder);
        assert!(!at.exists());
    }

    /// STEPPEZZI: a name written in the file never leads out of the folder of the assembly, where it is asked
    /// for, nor out of that of the copy: a path gives its last name, as on this computer, or nothing.
    #[test]
    fn no_name_leads_out_of_the_folder() {
        let asked = std::cell::RefCell::new(Vec::new());
        let sibling = |name: &str| {
            asked.borrow_mut().push(name.to_string());
            Some(b"made up".to_vec())
        };
        let model = of(&["../up.stp", "inner/in.stp", "..", ".", "a/..", "/", "C:drive.stp", "https://made.up/net.stp", "/whole/linux.stp", "C:\\\\whole\\\\windows.stp", "a\\X\\0Ab.stp", "./here.stp"]);
        let (_, folder) = gather(model.as_bytes(), "..", outside(model.as_bytes()), &sibling).unwrap();
        assert_eq!(*asked.borrow(), ["linux.stp", "windows.stp", "here.stp"]);
        assert_eq!(names_in(&folder.0), ["here.stp", "linux.stp", "model.step", "windows.stp"]);
    }

    /// STEPPEZZI: no more than `PARTS` names are asked for, and parts of parts no deeper than `LEVELS`: the
    /// model opens with those it has, and the rest is missing.
    #[test]
    fn parts_without_end() {
        let asked = std::cell::Cell::new(0);
        // Each part has one more of its own, for ever.
        let next = |_: &str| {
            asked.set(asked.get() + 1);
            Some(of(&[&format!("{}.stp", asked.get())]).into_bytes())
        };
        let gathered = |model: String, sibling: Sibling| {
            asked.set(0);
            let (file, _folder) = gather(model.as_bytes(), "model.stp", outside(model.as_bytes()), sibling).unwrap();
            (asked.get(), missing(model.as_bytes(), &file))
        };
        assert_eq!(gathered(of(&["0.stp"]), &next), (LEVELS, true));
        let many: Vec<String> = (0..PARTS + 5).map(|n| format!("{n}.stp")).collect();
        let empty = |_: &str| {
            asked.set(asked.get() + 1);
            Some(Vec::new())
        };
        assert_eq!(gathered(of(&many.iter().map(String::as_str).collect::<Vec<_>>()), &empty), (PARTS, true));
    }

    /// STEPPEZZI: a file closed, or Cancel, while its parts are read: no other is asked for.
    #[test]
    fn no_more_parts_once_left() {
        let left = std::rc::Rc::new(std::cell::Cell::new(false));
        let (stop, asked) = (left.clone(), std::cell::Cell::new(0));
        let sibling = |_: &str| {
            asked.set(asked.get() + 1);
            left.set(true);
            None
        };
        let model = of(&["a.stp", "b.stp"]);
        let gathered = crate::occt_engine::stopping_when(move || stop.get(), || gather(model.as_bytes(), "model.stp", outside(model.as_bytes()), &sibling).map(drop));
        assert_eq!((gathered, asked.get()), (Err(STOPPED.to_string()), 1));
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
            assert!(!missing(text(id, source, [a, b]).as_bytes(), &dir.join("model.stp")), "{i}");
        }
        assert!(missing(text("gone.stp", "", ["", "gone.stp"]).as_bytes(), &dir.join("model.stp")));
    }

    /// The part of a part: looked for in the same folder. A file among its own parts ends.
    #[test]
    fn the_parts_of_a_part() {
        let dir = Scratch::new("eyecansee-step-parts-inside");
        std::fs::write(dir.join("model.stp"), of(&["a.stp"])).unwrap();
        std::fs::write(dir.join("a.stp"), of(&["b.stp", "model.stp"])).unwrap();
        assert!(said(&dir, &["a.stp"]), "b.stp is not there");
        std::fs::write(dir.join("b.stp"), of(&["a.stp"])).unwrap();
        assert!(!said(&dir, &["a.stp"]));
    }

    /// Nothing said of a model in one file, of a document that is no part of the model (a drawing, a
    /// standard), of one with no name, of a text that is no STEP file or is cut.
    #[test]
    fn nothing_else_is_missing() {
        let of = |text: &str| missing(text.as_bytes(), Path::new("made-up/model.stp"));
        assert!(!of(&assembly(&[])));
        assert!(!of(&assembly(&[("made-up.pdf", "configuration controlled document version")])));
        assert!(!of(&assembly(&[("", "geometry"), (" ", "geometry")])));
        assert!(!of("DOCUMENT_FILE") && !of("DATA;#1=DOCUMENT_FILE('a.stp") && !of("DATA;#=DOCUMENT_FILE(;#x=DOCUMENT_TYPE('geometry');'"));
    }

    /// What the pretend engine (`occt::tests::fake`) runs at the start of a model: one triangle, for any.
    #[cfg(target_os = "linux")]
    const TRIANGLE: &str = "echo 'eyecansee-occt-engine 1'\nprintf 'ok 3 1 0\\n'\n\
        printf '\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000'\n\
        printf '\\000\\000\\200\\077\\000\\000\\000\\000\\000\\000\\000\\000'\n\
        printf '\\000\\000\\000\\000\\000\\000\\200\\077\\000\\000\\000\\000'\n\
        printf '\\000\\000\\000\\000\\001\\000\\000\\000\\002\\000\\000\\000'\nexit 0\n";

    /// STEPPEZZI: the engine finds the parts of an assembly from a phone or a server beside the file it
    /// is given; one that is not read does not stop the rest, and is said. A model with no parts
    /// elsewhere, and a thumbnail, ask for nothing.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_engine_finds_the_parts_of_a_remote_one() {
        use crate::occt_engine::Use;
        let dir = Scratch::new("eyecansee-step-parts-remote");
        let (program, seen) = (crate::occt::tests::fake(&dir), dir.join("seen"));
        let asked = std::cell::Cell::new(0);
        let sibling = |name: &str| {
            asked.set(asked.get() + 1);
            (name == "beside.stp").then(|| of(&[]).into_bytes())
        };
        // What was beside the file given, what was asked for, what was said.
        let read = |use_, parts: &[&str]| {
            let text = format!("echo \"$2\" > '{0}'\ntest -f \"${{2%/*}}/beside.stp\" && echo found >> '{0}'\n{TRIANGLE}{1}", seen.display(), of(parts));
            asked.set(0);
            let mesh = crate::occt::read_with(Some(program.clone()), use_, std::time::Duration::from_secs(60), text.as_bytes(), "DCIM/model.stp", &sibling).unwrap();
            let seen = std::fs::read_to_string(&seen).unwrap();
            let given = Path::new(seen.lines().next().unwrap());
            assert!(!given.exists() && !given.parent().unwrap().join("beside.stp").exists(), "{seen} left");
            (seen.lines().count() == 2, asked.get(), mesh.warnings)
        };
        assert_eq!(read(Use::Viewer, &["beside.stp"]), (true, 1, vec![]));
        assert_eq!(read(Use::Batch, &["gone.stp", "beside.stp"]), (true, 2, vec![MISSING]));
        assert_eq!(read(Use::Viewer, &[]), (false, 0, vec![]));
        assert_eq!(read(Use::Thumbnail, &["beside.stp"]), (false, 0, vec![]));
    }

    /// The viewer says it of the assembly, Save as… and Export of the new file, in both languages;
    /// nothing for a thumbnail.
    #[cfg(target_os = "linux")]
    #[test]
    fn said_when_it_opens() {
        use crate::i18n::I18n;
        use crate::occt_engine::Use;
        let dir = Scratch::new("eyecansee-step-parts-said");
        let program = crate::occt::tests::fake(&dir);
        let read = |use_, part: &str| {
            let text = format!("{TRIANGLE}{}", of(&[part]));
            std::fs::write(dir.join("model.stp"), &text).unwrap();
            crate::occt::from_file_as(Some(dir.join("model.stp")), use_, || crate::occt::read_with(Some(program.clone()), use_, std::time::Duration::from_secs(60), text.as_bytes(), "model.stp", &|_| panic!("a file of this computer asked for"))).unwrap().warnings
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
