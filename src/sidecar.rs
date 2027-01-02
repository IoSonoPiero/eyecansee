//! The `.xmp` file beside a photo, its "sidecar" (#24): where Lightroom, Camera Raw, darktable
//! and digiKam keep what the person wrote about the photo (title, keywords, rating, label,
//! author, copyright, position) and how they develop it, always for a RAW file, which they do not
//! write into, and for any photo with darktable and with digiKam when set so. Two names are in
//! use: `foo.CR2.xmp` (darktable, digiKam: one sidecar for each file, even with a `foo.JPG`
//! beside) and `foo.xmp` (Adobe, the XMP specification, digiKam "compatible with commercial
//! programs"). As digiKam does, the first is looked for first. `foo.xmp` is that of the file whose
//! extension its `photoshop:SidecarForExtension` names (Lightroom writes it); without it, of the
//! RAW photo with that name if there is one (Lightroom takes a JPEG shot with a RAW as part of
//! the RAW), otherwise of the photo; of both with two (`shared`). A RAW photo's sidecar counts
//! instead of the XMP inside it, as in Lightroom; another photo's adds to it, its own values
//! counting first, as in digiKam (`xmp::with_sidecar`).

use std::collections::HashSet;

use crate::source::Store;
use crate::trash::Count;

/// A sidecar found: its file name and content.
pub struct Sidecar {
    pub name: String,
    pub xmp: Vec<u8>,
}

/// Larger than any sidecar seen (darktable's with a long history: some hundred KB): not one.
pub(crate) const MAX: u64 = 8 << 20;

/// The paths a photo's sidecar can have, in the order they are looked for (none for a file that
/// is not a photo): `foo.CR2.xmp` first, then `foo.xmp`, each with the extension in small and
/// capital letters.
pub fn names(path: &str) -> Vec<String> {
    if !crate::decode::is_image(path) || path.ends_with('/') {
        return Vec::new();
    }
    let stem = path.rsplit_once('.').map_or(path, |(s, _)| s);
    let mut out: Vec<String> = Vec::new();
    for base in [path, stem] {
        for ext in ["xmp", "XMP"] {
            let name = format!("{base}.{ext}");
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// The sidecars of the RAW photo named `own` among `names`, the names in its folder (no path),
/// in the order of `names`.
pub fn among(own: &str, taken: &HashSet<String>) -> Vec<String> {
    names(own).into_iter().filter(|n| taken.contains(n)).collect()
}

/// A name without its extension.
fn stem(own: &str) -> &str {
    own.rsplit_once('.').map_or(own, |(s, _)| s)
}

/// The name the sidecar `side` of the photo named `own` takes when the photo becomes `new`, with
/// the same pattern: `a.CR2.xmp` of `a.CR2` → `a (2).CR2.xmp`, `a.xmp` → `a (2).xmp`.
pub fn renamed(own: &str, side: &str, new: &str) -> String {
    if let Some(rest) = side.strip_prefix(own).filter(|r| r.starts_with('.')) {
        return format!("{new}{rest}");
    }
    match side.strip_prefix(stem(own)) {
        Some(rest) => format!("{}{rest}", stem(new)),
        None => side.to_string(),
    }
}

/// As `source::free_name` for a photo and its sidecars `sides`: `own` if it and the names its
/// sidecars would take are all free (`taken` says which are not), otherwise "own (2).ext" and so
/// on, the sidecars renamed with it ("a (2).CR2.xmp"), where names are counted as `count` says.
pub(crate) fn free_pair(count: Count, taken: impl Fn(&str) -> bool, own: &str, sides: &[String]) -> String {
    let free = |n: &str| !taken(n) && sides.iter().all(|s| !taken(&renamed(own, s, n)));
    if free(own) {
        return own.to_string();
    }
    // Short enough for the names of the sidecars too, which are longer (NOM255).
    let fits = |new: &str| count.fits(own, new) && sides.iter().all(|s| count.fits(s, &renamed(own, s, new)));
    (2..).map(|n| crate::trash::numbered(own, n, fits)).find(|n| free(n)).unwrap_or_default()
}

/// Whether a sidecar named `found` is that of `path` without looking inside: `foo.CR2.xmp` is
/// always that of `foo.CR2`; `None` for a `foo.xmp`, which may be that of another photo named
/// `foo` (`belongs`).
pub fn surely(path: &str, found: &str) -> Option<bool> {
    let (path, found) = (crate::source::name(path), crate::source::name(found));
    (found.len() > path.len() && found.starts_with(path)).then_some(true)
}

/// Whether the sidecar `found` (a `foo.xmp`, with `photoshop:SidecarForExtension` `for_ext`)
/// is that of `path`, `raw_beside` telling if a RAW photo of the same name is in its folder.
pub fn belongs(path: &str, found: &str, for_ext: Option<&str>, raw_beside: bool) -> bool {
    if let Some(sure) = surely(path, found) {
        return sure;
    }
    let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
    match for_ext {
        Some(e) => e.eq_ignore_ascii_case(ext),
        None => crate::decode::is_raw(path) || !raw_beside,
    }
}

/// Whether the sidecar `found` of the photo `path` (`belongs`), with content `xmp`, is shared
/// with another photo of its name among `names`, those of its folder: a `foo.xmp` naming no
/// extension beside `foo.CR2` and `foo.NEF`, or beside `foo.jpg` and `foo.png` with no RAW photo
/// (TD13). It counts for both, and stays where it is when one of them is deleted, renamed or
/// moved (Piero, 19/12); a copy takes a copy of it.
pub fn shared(path: &str, found: &str, xmp: &[u8], names: &HashSet<String>) -> bool {
    let own = crate::source::name(path);
    surely(path, found).is_none() && sidecar_for(xmp).is_none() && photos_named(path, names).any(|n| n != own)
}

/// The XML of an XMP packet, without what is before and after it (a BOM, blanks).
fn xml(xmp: &[u8]) -> String {
    String::from_utf8_lossy(xmp).trim_start_matches(|c| c != '<').trim_end_matches(|c| c != '>').to_string()
}

/// `photoshop:SidecarForExtension` of an XMP packet.
pub fn sidecar_for(xmp: &[u8]) -> Option<String> {
    let text = xml(xmp);
    let doc = roxmltree::Document::parse(&text).ok()?;
    let key = ("http://ns.adobe.com/photoshop/1.0/", "SidecarForExtension");
    doc.descendants().find_map(|n| n.attribute(key).map(str::to_string).or_else(|| n.has_tag_name(key).then(|| n.text().unwrap_or("").trim().to_string())))
}

/// Whether a RAW photo other than `path` has its name, without the extension, among `names`.
pub fn raw_beside(path: &str, names: &HashSet<String>) -> bool {
    let own = crate::source::name(path);
    names.iter().any(|n| n != own && stem(n) == stem(own) && crate::decode::is_raw(n))
}

/// The photos among `names` that a `foo.xmp` naming no extension is of together with `path`, its
/// name without the extension included (`belongs`): the RAW photos of its name for a RAW photo,
/// the photos of its name otherwise.
pub fn photos_named<'a>(path: &str, names: &'a HashSet<String>) -> impl Iterator<Item = &'a String> {
    let own = stem(crate::source::name(path)).to_string();
    let raw = crate::decode::is_raw(path);
    names.iter().filter(move |n| stem(n) == own && crate::decode::is_image(n) && (!raw || crate::decode::is_raw(n)))
}

/// Whether the sidecar `found` with content `xmp` is that of `path` (`belongs`); the names of its
/// folder are read only when they decide it (a `foo.xmp` naming no extension, beside a photo that
/// is not RAW), or taken from `names` when given.
pub async fn is_its(op: &Store, path: &str, found: &str, xmp: &[u8], names: Option<&HashSet<String>>) -> bool {
    if let Some(sure) = surely(path, found) {
        return sure;
    }
    let for_ext = sidecar_for(xmp);
    let beside = if for_ext.is_some() || crate::decode::is_raw(path) {
        false
    } else if let Some(names) = names {
        raw_beside(path, names)
    } else {
        raw_beside(path, &op.names(&crate::source::parent(path)).await.unwrap_or_default())
    };
    belongs(path, found, for_ext.as_deref(), beside)
}

/// Whether `side`, on this computer, is a link that leads out of its folder, or nowhere: the file it
/// leads to, perhaps a private one, is not the photo's, and goes neither with its copy nor into it
/// (audit L30.2, L30.3). A link of a server or a phone is the server's to follow.
pub(crate) async fn leads_out(op: &Store, side: &str) -> bool {
    let Some(file) = op.local_file(side) else { return false };
    let out = move || {
        let real = |p: &std::path::Path| p.canonicalize().ok();
        let inside = || real(&file).zip(file.parent().and_then(real)).is_some_and(|(f, dir)| f.starts_with(dir));
        file.symlink_metadata().is_ok_and(|m| m.is_symlink()) && !inside()
    };
    let out = tokio::task::spawn_blocking(out).await.unwrap_or(true);
    if out {
        log!("{side:?} is a link out of its folder: not taken as a sidecar");
    }
    out
}

/// The sidecars of `path` there are (`names`), links out of the folder aside (`leads_out`). Asked with
/// `exists`: on a phone it answers from the folder's listing (the size of a missing file would list
/// the folder again, each time), on a server it is one request.
async fn found(op: &Store, path: &str) -> Vec<String> {
    let mut out = Vec::new();
    for name in names(path) {
        if op.exists(&name).await && !leads_out(op, &name).await {
            out.push(name);
        }
    }
    out
}

/// What the sidecar `side` holds; `None`: larger than any sidecar, and not read to know it (audit
/// L30.5). On an FTP server without SIZE (R16.1, SIDFTP) read no further than what tells that.
pub(crate) async fn contents(op: &Store, side: &str) -> Result<Option<Vec<u8>>, crate::source::Error> {
    let xmp = match op.size(side).await {
        Ok(size) if size > MAX => return Ok(None),
        Ok(_) => op.read(side).await?,
        Err(e) if matches!(op, Store::Ftp(_)) && e.0 == "error-detail" => op.read_range(side, 0, MAX + 1).await?,
        Err(e) => return Err(e),
    };
    Ok(Some(xmp).filter(|xmp| xmp.len() as u64 <= MAX))
}

/// The sidecar of `path`, if it has one that is its own (`is_its`). A file that is not well-formed
/// XML is not one: whatever it holds would go into the copies of the photo as it is (audit L30.3).
pub async fn read(op: &Store, path: &str) -> Option<Sidecar> {
    for name in found(op, path).await {
        let Ok(Some(xmp)) = contents(op, &name).await else { continue };
        if roxmltree::Document::parse(&xml(&xmp)).is_err() {
            log!("{name:?} is not XMP: not taken as a sidecar");
            continue;
        }
        if is_its(op, path, &name, &xmp, None).await {
            return Some(Sidecar { name: crate::source::name(&name).to_string(), xmp });
        }
    }
    None
}

/// What the metadata saved for `path` depend on beside it: name, size and, for a file on this
/// computer, date of each file that can be its sidecar ("" without one): the first may not be the one
/// `read` takes, which only reading them tells (RILDUB R16.1). A rating changed from 3 to 4 stars keeps the
/// size: on phones and servers it is seen when the folder is read again. Where the server does not
/// tell the size, it is that of what is read (`contents`).
pub async fn key(op: &Store, path: &str) -> String {
    let mut keys = Vec::new();
    for name in found(op, path).await {
        let size = match op.size(&name).await {
            Ok(size) => Some(size),
            Err(_) => contents(op, &name).await.ok().flatten().map(|xmp| xmp.len() as u64),
        };
        let Some(size) = size else { continue };
        let date = op
            .local_file(&name)
            .and_then(|f| std::fs::metadata(f).ok()?.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        keys.push(format!("xmp {} {size} {date}", crate::source::name(&name)));
    }
    keys.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An XMP that says nothing.
    const EMPTY: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"/>"#;

    /// The sidecars follow the photo's name, each in its own pattern, and a free name is free
    /// for the photo and its sidecars together.
    #[test]
    fn names_that_follow() {
        let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<std::collections::HashSet<_>>();
        let folder = set(&["a.CR2", "a.CR2.xmp", "a.xmp", "a.JPG", "b.NEF", "ab.xmp", "a.jpg.xmp"]);
        assert_eq!(among("a.CR2", &folder), ["a.CR2.xmp", "a.xmp"]);
        assert!(among("b.NEF", &folder).is_empty());
        // By name only: whose `a.xmp` is, `is_its` says.
        assert_eq!(among("a.JPG", &folder), ["a.xmp"]);
        assert_eq!(among("a.jpg", &folder), ["a.jpg.xmp", "a.xmp"]);
        assert_eq!(renamed("a.CR2", "a.CR2.xmp", "a (2).CR2"), "a (2).CR2.xmp");
        assert_eq!(renamed("a.CR2", "a.xmp", "a (2).CR2"), "a (2).xmp");
        assert_eq!(renamed("a.CR2", "a.CR2.XMP", "sea.cr2"), "sea.cr2.XMP");
        assert_eq!(renamed("a.CR2", "a.XMP", "sea.cr2"), "sea.XMP");
        let sides = ["a.CR2.xmp".to_string(), "a.xmp".to_string()];
        let has = |names: &[&str]| {
            let names = set(names);
            move |n: &str| names.contains(n)
        };
        assert_eq!(free_pair(Count::HERE, has(&["b.CR2"]), "a.CR2", &sides), "a.CR2");
        assert_eq!(free_pair(Count::HERE, has(&["a.CR2"]), "a.CR2", &sides), "a (2).CR2");
        // The photo's name is free, its sidecar's is not: both change.
        assert_eq!(free_pair(Count::HERE, has(&["a.xmp"]), "a.CR2", &sides), "a (2).CR2");
        assert_eq!(free_pair(Count::HERE, has(&["a.CR2", "a (2).xmp", "a (3).CR2.xmp"]), "a.CR2", &sides), "a (4).CR2");
        assert_eq!(free_pair(Count::HERE, has(&["raw"]), "raw", &[]), "raw (2)");
    }

    #[test]
    fn names_of_a_raw_photo() {
        assert_eq!(names("d/IMG_1.CR2"), ["d/IMG_1.CR2.xmp", "d/IMG_1.CR2.XMP", "d/IMG_1.xmp", "d/IMG_1.XMP"]);
        assert_eq!(names("d/IMG_1.jpg")[..2], ["d/IMG_1.jpg.xmp", "d/IMG_1.jpg.XMP"]);
        assert!(names("d/a.mp4").is_empty() && names("d/a.txt").is_empty() && names("d/").is_empty());
    }

    /// `foo.CR2.xmp` is always the RAW's; `foo.xmp` that of the extension it names, otherwise of
    /// the RAW photo of that name, otherwise of the photo.
    #[test]
    fn whose_sidecar() {
        let for_ext = |e: &str| format!(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" photoshop:SidecarForExtension="{e}"/></rdf:RDF></x:xmpmeta>"#);
        assert_eq!(sidecar_for(for_ext("cr2").as_bytes()).as_deref(), Some("cr2"));
        assert_eq!(sidecar_for(b"<x:xmpmeta/>"), None);
        assert!(belongs("d/a.CR2", "d/a.xmp", Some("cr2"), false));
        assert!(!belongs("d/a.CR2", "d/a.xmp", Some("JPG"), false));
        assert!(belongs("d/a.CR2", "d/a.CR2.xmp", Some("JPG"), false));
        assert!(belongs("d/a.CR2", "d/a.xmp", None, true));
        assert!(belongs("d/a.jpg", "d/a.xmp", None, false) && !belongs("d/a.jpg", "d/a.xmp", None, true));
        assert!(belongs("d/a.jpg", "d/a.jpg.xmp", None, true) && belongs("d/a.JPG", "d/a.xmp", Some("JPG"), true));
        let folder: HashSet<String> = ["a.jpg", "a.NEF", "b.png", "b.xmp"].map(String::from).into();
        assert!(raw_beside("d/a.jpg", &folder) && !raw_beside("d/b.png", &folder) && !raw_beside("d/a.NEF", &folder));
    }

    /// TD13: a `foo.xmp` naming no extension beside two photos named `foo` is shared by them;
    /// one that names its extension, a `foo.CR2.xmp` or one beside a single RAW is not.
    #[test]
    fn td13_a_sidecar_shared_by_two_photos() {
        let for_ext = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" photoshop:SidecarForExtension="CR2"/></rdf:RDF></x:xmpmeta>"#;
        let two: HashSet<String> = ["a.CR2", "a.NEF", "a.xmp", "a.CR2.xmp"].map(String::from).into();
        let one: HashSet<String> = ["a.CR2", "a.JPG", "a.xmp"].map(String::from).into();
        assert!(shared("d/a.CR2", "d/a.xmp", b"<x:xmpmeta/>", &two) && shared("d/a.NEF", "d/a.xmp", b"<x:xmpmeta/>", &two));
        assert!(!shared("d/a.CR2", "d/a.xmp", for_ext, &two));
        assert!(!shared("d/a.CR2", "d/a.CR2.xmp", b"<x:xmpmeta/>", &two));
        assert!(!shared("d/a.CR2", "d/a.xmp", b"<x:xmpmeta/>", &one));
        let photos: HashSet<String> = ["a.jpg", "a.png", "a.xmp"].map(String::from).into();
        assert!(shared("d/a.jpg", "d/a.xmp", b"<x:xmpmeta/>", &photos));
    }

    /// Looked for on a source: the darktable name wins, the key follows the sidecar.
    #[test]
    fn found_on_a_source() {
        let dir = std::env::temp_dir().join(format!("eyecansee-sidecar-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("d")).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        std::fs::write(dir.join("d/a.NEF"), b"raw").unwrap();
        assert!(rt.block_on(read(&op, "d/a.NEF")).is_none());
        assert_eq!(rt.block_on(key(&op, "d/a.NEF")), "");
        std::fs::write(dir.join("d/a.xmp"), EMPTY).unwrap();
        assert_eq!(rt.block_on(read(&op, "d/a.NEF")).unwrap().name, "a.xmp");
        let lightroom = rt.block_on(key(&op, "d/a.NEF"));
        std::fs::write(dir.join("d/a.NEF.xmp"), format!("{EMPTY} ")).unwrap();
        let s = rt.block_on(read(&op, "d/a.NEF")).unwrap();
        assert_eq!((s.name.as_str(), s.xmp.len()), ("a.NEF.xmp", EMPTY.len() + 1));
        let darktable = rt.block_on(key(&op, "d/a.NEF"));
        let named = |name: &str, len: usize| format!("xmp {name} {len} ");
        assert!(lightroom.starts_with(&named("a.xmp", EMPTY.len())) && darktable.starts_with(&named("a.NEF.xmp", EMPTY.len() + 1)), "{lightroom} {darktable}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// RILDUB R16.1: beside an `a.jpg.xmp` that is not XMP the sidecar is `a.xmp`, and its change is seen: the
    /// key followed the other alone, and the details stayed those of before.
    #[test]
    fn the_key_follows_the_sidecar_read() {
        let dir = std::env::temp_dir().join(format!("eyecansee-sidecar-key-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        std::fs::write(dir.join("a.jpg.xmp"), b"made-up text, not XML").unwrap();
        std::fs::write(dir.join("a.xmp"), EMPTY).unwrap();
        let (read, before) = (rt.block_on(read(&op, "a.jpg")).map(|s| s.name), rt.block_on(key(&op, "a.jpg")));
        std::fs::write(dir.join("a.xmp"), format!("{EMPTY} ")).unwrap();
        let after = rt.block_on(key(&op, "a.jpg"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(read.as_deref(), Some("a.xmp"));
        assert_ne!(before, after);
    }

    /// Audit L30.3: a file beside a photo that is not XMP is not its sidecar, whatever its name, nor
    /// is a link that leads out of the photo's folder (or nowhere): what they hold does not go into
    /// a copy of the photo. A link to a file of the same folder is one.
    #[test]
    fn a_link_out_of_the_folder_and_a_text_are_no_sidecar() {
        let dir = std::env::temp_dir().join(format!("eyecansee-sidecar-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("d")).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let read = |path: &str| rt.block_on(read(&op, path)).map(|s| s.name);
        // Made up, as all the rest here.
        std::fs::write(dir.join("d/text.jpg.xmp"), b"made-up text, not XML").unwrap();
        std::fs::write(dir.join("d/cut.jpg.xmp"), &EMPTY[..EMPTY.len() - 2]).unwrap();
        assert_eq!((read("d/text.jpg"), read("d/cut.jpg")), (None, None));
        // After one that is not, the other name is still looked at.
        std::fs::write(dir.join("d/text.xmp"), EMPTY).unwrap();
        assert_eq!(read("d/text.jpg").as_deref(), Some("text.xmp"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            std::fs::write(dir.join("outside.xmp"), EMPTY).unwrap();
            std::fs::write(dir.join("d/shared.xmp"), EMPTY).unwrap();
            symlink(dir.join("outside.xmp"), dir.join("d/out.jpg.xmp")).unwrap();
            symlink("shared.xmp", dir.join("d/in.jpg.xmp")).unwrap();
            symlink("nowhere.xmp", dir.join("d/lost.jpg.xmp")).unwrap();
            assert_eq!((read("d/out.jpg"), read("d/lost.jpg")), (None, None));
            assert_eq!(rt.block_on(key(&op, "d/out.jpg")), "");
            assert_eq!(read("d/in.jpg").as_deref(), Some("in.jpg.xmp"));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
