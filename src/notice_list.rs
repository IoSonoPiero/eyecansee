//! The message windows that tell how a work ended (a copy, an export, a turn in the grid), built
//! by one function so that they all read the same (Piero, 21/11): the title says the whole
//! (`told`), what was done is plain text, and each thing not done is a part (`Part`) with a heading
//! in bold that counts its names, the names as a list, in the order of the grid
//! (`source::natural`), each with why in a few words when it is known, and a short sentence after
//! them when it helps (Piero, 23/12: the problem is what stands out). At most `LISTED` names
//! shown, then "and N more" as the last item, and Copy with every name and the whole reasons
//! (Piero, 20/11: the window grew past the screen, and Copy took only the names shown). The window
//! names a folder by its name and a file from the folder pasted on (`common_folder`); Copy has the
//! whole paths.

use crate::i18n::I18n;
use crate::save_dialogs::{Notice, md, plain};

/// The most names a list shows; the others are counted.
pub(crate) const LISTED: usize = 10;

/// A name as an item of a list (Markdown): a line break in a name ("a\nb.jpg") would split it,
/// so control characters show as �.
pub(crate) fn item(name: &str) -> String {
    md(&name.chars().map(|c| if c.is_control() { '\u{FFFD}' } else { c }).collect::<String>())
}

/// `said`, an error of the file `name`, to go after its name: without it when it starts with it
/// ("a.mkv: the file is damaged…", or with the name in quotes), which showed it twice (Piero, 27/12).
pub(crate) fn past_name<'a>(name: &str, said: &'a str) -> &'a str {
    let after = |start: &str| said.strip_prefix(start).and_then(|rest| rest.strip_prefix(": "));
    after(name).or_else(|| after(&format!("\"{name}\""))).unwrap_or(said)
}

/// `name` (a path shown) in the quotes of the names in the other windows when it starts or ends
/// with a space, or its last item does: it was not seen, and it is why the file was left out.
fn spaces_seen(name: &str) -> String {
    let blank = |n: &str| n.trim() != n;
    if blank(name) || blank(crate::source::name(name)) { format!("\"{name}\"") } else { name.to_string() }
}

/// `items` (Markdown, one line each) as a list, the first `LISTED`, then "and N more" as its last
/// item, in line with the names, said with the Fluent id `more_id` (`list-more`, or
/// `list-more-images` where the names are pictures: "e altre 5" in Italian).
pub(crate) fn shortened(i18n: &I18n, items: &[String], more_id: &str) -> String {
    first_of(i18n, items, 0, more_id)
}

/// `shortened`, with `unnamed` more that have no name to show.
fn first_of(i18n: &I18n, items: &[String], unnamed: usize, more_id: &str) -> String {
    let more = and_more(i18n, more_id, items.len().saturating_sub(LISTED) + unnamed);
    items.iter().take(LISTED).chain(&more).map(|i| format!("- {i}")).collect::<Vec<_>>().join("\n")
}

/// "and N more" (`more_id`), the last item of a list; `None` for none.
fn and_more(i18n: &I18n, more_id: &str, n: usize) -> Option<String> {
    (n > 0).then(|| i18n.t_args(more_id, &[("n", &n.to_string())]))
}

/// What Copy puts on the clipboard: `intro` (Markdown) as it reads, then each list under its
/// heading (plain text, none when empty) with all its items, one a line.
pub(crate) fn copied(intro: &str, lists: &[(&str, &[String])]) -> String {
    let mut blocks: Vec<String> = Some(plain(intro)).filter(|i| !i.is_empty()).into_iter().collect();
    for (heading, items) in lists {
        let lines = items.iter().map(|i| format!("- {}", plain(i)));
        blocks.push(Some(heading.to_string()).filter(|h| !h.is_empty()).into_iter().chain(lines).collect::<Vec<_>>().join("\n"));
    }
    blocks.join("\n\n")
}

/// The deepest folder that holds all of `paths` (their own parents, not themselves), ending with
/// its separator; empty when there is none. The names of a list are said from there on: short, and
/// never two alike, as the same start is taken from each.
pub(crate) fn common_folder<'a>(paths: impl IntoIterator<Item = &'a str>) -> &'a str {
    let parent = |p: &'a str| {
        let sep = if p.contains('/') { '/' } else { '\\' };
        p.trim_end_matches(sep).rfind(sep).map_or("", |i| &p[..=i])
    };
    let mut paths = paths.into_iter();
    let mut top = paths.next().map_or("", parent);
    for p in paths {
        while !parent(p).starts_with(top) {
            top = parent(top);
        }
    }
    top
}

/// A line of a list: a file, a folder, a model.
pub(crate) struct Entry {
    /// Its name, as it is: the list is in the order of the names.
    pub(crate) name: String,
    /// Why, in a few words after the name (plain text); empty: the name alone.
    pub(crate) why: String,
    /// The line as Copy takes it (plain text) when it says more than the list: the whole
    /// reason, the text of a library. `None`: the line as shown.
    pub(crate) whole: Option<String>,
}

impl Entry {
    /// The item at `path`, named from the folder `top` on; Copy has the whole path, in quotes too
    /// when the list has them (`spaces_seen`): pasted, a space at its end would not be seen either.
    pub(crate) fn below(top: &str, path: &str) -> Entry {
        let name = path.strip_prefix(top).filter(|n| !n.is_empty()).unwrap_or(path);
        Entry { name: name.to_string(), why: String::new(), whole: Some(spaces_seen(path)) }
    }

    /// The line as the list shows it (Markdown).
    fn shown(&self) -> String {
        let name = item(&spaces_seen(&self.name));
        if self.why.is_empty() { name } else { format!("{name}: {}", md(&self.why)) }
    }
}

/// One of the things a message has to say, about some names.
pub(crate) struct Part {
    /// Said in bold over the names, with how many they are ("4 models not exported").
    heading: String,
    /// A short sentence after the names (Markdown); empty: none.
    why: String,
    /// In the order of the names, then those `followed`.
    entries: Vec<Entry>,
    /// The Fluent id of "and N more" (`shortened`).
    more: &'static str,
    /// Files the heading counts beside `entries`, whose names are not known (`counting`): in "and N
    /// more" too, also in Copy.
    unnamed: usize,
}

impl Part {
    /// The part about `entries`, its words by how many they are (`$n`): the Fluent ids of the
    /// heading and of the sentence after them (`""`: none).
    pub(crate) fn of(i18n: &I18n, heading: &str, why: &str, mut entries: Vec<Entry>) -> Part {
        let n = entries.len().to_string();
        let say = |id: &str| if id.is_empty() { String::new() } else { i18n.t_args(id, &[("n", n.as_str())]) };
        entries.sort_by(|a, b| crate::source::natural(&a.name, &b.name));
        Part { heading: say(heading), why: say(why), entries, more: "list-more", unnamed: 0 }
    }

    /// `self` with `entries` after its own, in the order given.
    pub(crate) fn followed(mut self, entries: Vec<Entry>) -> Part {
        self.entries.extend(entries);
        self
    }

    /// `self` under `heading` (plain text), if any, which counts `files` in all: its names and others
    /// not known (D441).
    pub(crate) fn counting(self, heading: Option<String>, files: usize) -> Part {
        match heading {
            Some(heading) => Part { heading, unnamed: files.saturating_sub(self.entries.len()), ..self },
            None => self,
        }
    }

    /// `of`, about names alone.
    pub(crate) fn named(i18n: &I18n, heading: &str, why: &str, names: &[String]) -> Part {
        Part::of(i18n, heading, why, names.iter().map(|n| Entry { name: n.clone(), why: String::new(), whole: None }).collect())
    }

    /// `self` with `line` (Markdown), if any, after the sentence of the part.
    pub(crate) fn because(mut self, line: Option<String>) -> Part {
        if let Some(line) = line {
            self.why = if self.why.is_empty() { line } else { format!("{}\n{line}", self.why) };
        }
        self
    }

    /// As the window shows it (Markdown).
    fn shown(&self, i18n: &I18n) -> String {
        let lines: Vec<String> = self.entries.iter().map(Entry::shown).collect();
        self.with_why(format!("**{}**\n{}", md(&self.heading), first_of(i18n, &lines, self.unnamed, self.more)), &self.why)
    }

    /// As Copy takes it: every name, the whole reasons.
    fn copied(&self, i18n: &I18n) -> String {
        // `copied` takes its lines as Markdown: that of a name is put back for it.
        let lines = self.entries.iter().map(|e| e.whole.as_deref().map_or_else(|| e.shown(), md));
        let lines: Vec<String> = lines.chain(and_more(i18n, self.more, self.unnamed)).collect();
        self.with_why(copied("", &[(&self.heading, &lines)]), &plain(&self.why))
    }

    fn with_why(&self, list: String, why: &str) -> String {
        if why.is_empty() { list } else { format!("{list}\n\n{why}") }
    }
}

/// The message at the end of a work: `title` says the whole ("Copy finished"), `intro`
/// (Markdown, may be empty) what was done, as the window shows it and as Copy takes it (the
/// folder by its name, and whole), then the parts that have names, each under its heading; with the
/// warning triangle when there is one. Copy takes every name.
pub(crate) fn told(i18n: &I18n, title: String, [intro, whole]: [&str; 2], parts: Vec<Part>) -> Notice {
    let parts: Vec<Part> = parts.into_iter().filter(|p| !p.entries.is_empty()).collect();
    let join = |intro: String, parts: Vec<String>| Some(intro).filter(|i| !i.is_empty()).into_iter().chain(parts).collect::<Vec<_>>().join("\n\n");
    let text = join(intro.to_string(), parts.iter().map(|p| p.shown(i18n)).collect());
    let copy = (!parts.is_empty() || whole != intro).then(|| join(plain(whole), parts.iter().map(|p| p.copied(i18n)).collect()));
    Notice { copy, warning: !parts.is_empty(), ended: true, ..Notice::new(title, text) }
}

/// `told`, with a last line that says the guide has more ("More in the guide (F1)."), also in
/// Copy: F1 opens `page` while the message is up (`Notice::help`).
pub(crate) fn with_guide(i18n: &I18n, told: Notice, page: &'static str) -> Notice {
    let more = i18n.t("notice-guide");
    let copy = told.copy.map(|c| format!("{c}\n\n{more}"));
    Notice { text: format!("{}\n\n{more}", told.text), copy, help: Some(page), ..told }
}

/// The message at the end of a turn or a flip in the grid (`title`, and `done`: what was saved),
/// with the pictures it left out: those that cannot be saved over themselves (`skipped`:
/// animated…, or in a format not written, as `replace::rewritten` names
/// them), those too large for the memory (`large`, #177), and those that could not be read or
/// written (`failed`), each with its error; a phone gone said once, on top, with how many it left
/// not done (P267), and in the title that it stopped.
pub(crate) fn turned(i18n: &I18n, title: String, done: &str, skipped: &[String], large: &[String], failed: &[(String, crate::source::Error)]) -> Notice {
    // Pictures: "e altre 5" in Italian, not "e altri 5" (Piero, 21/11).
    let pictures = |heading, why, names| Part { more: "list-more-images", ..Part::named(i18n, heading, why, names) };
    let (inside, format): (Vec<_>, Vec<_>) = skipped.iter().map(|s| s.split_once('\u{1}').unwrap_or((s, s))).partition(|(_, real)| crate::encode::saves_back(real));
    let names = |files: Vec<(&str, &str)>| files.into_iter().map(|(name, _)| name.to_string()).collect::<Vec<_>>();
    let (inside, format) = (names(inside), names(format));
    let error = |(name, (id, detail)): &(String, crate::source::Error)| {
        let said = past_name(name, &i18n.error(id, detail)).replace('\n', " ");
        Entry { name: name.clone(), why: i18n.brief(id, detail).unwrap_or_else(|| said.clone()), whole: Some(format!("{name}: {said}")) }
    };
    let (gone, failed): (Vec<_>, Vec<_>) = failed.iter().partition(|(_, e)| crate::mtp::unanswering(e));
    let errors = Part::of(i18n, "summary-errors", "", failed.into_iter().map(error).collect());
    let top = gone.first().map(|(_, (id, detail))| stopped_by_phone(i18n, (id, detail), done, gone.len()));
    let title = if top.is_some() { i18n.t("batch-done-stopped") } else { title };
    let done = top.as_deref().unwrap_or(done);
    let notice = told(i18n, title, [done, done], vec![pictures("batch-skipped-heading", "batch-skipped-why", &inside), pictures("batch-skipped-heading", "batch-skipped-format", &format), pictures("summary-too-large", "", large), errors]);
    Notice { warning: notice.warning || top.is_some(), ..notice }
}

/// The top of the message of a work stopped by a phone gone (`error`): that, in bold, what was
/// `done` (Markdown, may be empty) and how many files were not (`left`).
pub(crate) fn stopped_by_phone(i18n: &I18n, (id, detail): (&str, &str), done: &str, left: usize) -> String {
    let lines = [crate::save_dialogs::headed(&i18n.error_md(id, detail)), done.to_string(), i18n.t_args("summary-not-done", &[("n", &left.to_string())])];
    lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("dir_{i}/a*{i}.jpg")).collect()
    }

    /// Ten names shown whole; eleven: ten and "and 1 more", in the singular, as the last item of
    /// the list; fifteen: "and 5 more"; in both languages.
    #[test]
    fn ten_then_more() {
        let (en, it) = (I18n::new("en"), I18n::new("it"));
        let items = |n: usize| names(n).iter().map(|s| item(s)).collect::<Vec<_>>();
        let ten = shortened(&en, &items(10), "list-more");
        assert_eq!(ten.lines().count(), 10);
        assert!(ten.ends_with(&format!("- {}", md("dir_10/a*10.jpg"))) && !ten.contains("more"), "{ten}");
        assert_eq!(shortened(&en, &items(11), "list-more").matches("\n- ").count(), 10);
        assert!(shortened(&en, &items(11), "list-more").ends_with(&format!("- {}\n- and 1 more", md("dir_10/a*10.jpg"))));
        assert!(shortened(&en, &items(15), "list-more").ends_with("\n- and 5 more"));
        assert!(shortened(&it, &items(11), "list-more").ends_with("\n- e un altro"));
        assert!(shortened(&it, &items(15), "list-more").ends_with("\n- e altri 5"));
        assert_eq!(shortened(&it, &[], "list-more"), "");
        // Pictures: feminine in Italian, the same in English.
        assert!(shortened(&it, &items(11), "list-more-images").ends_with("\n- e un'altra"));
        assert!(shortened(&it, &items(15), "list-more-images").ends_with("\n- e altre 5"));
        assert!(shortened(&en, &items(15), "list-more-images").ends_with("\n- and 5 more"));
    }

    /// Copy takes the lists under a heading each, with every item, as the summary of Convert…
    /// has them; the text before them as it reads.
    #[test]
    fn copy_under_headings() {
        let (a, b) = (vec![md("x.txt")], vec![md("y.heic"), md("z.raw")]);
        assert_eq!(copied("**2** done.", &[("Kind:", &a), ("Format:", &b)]), "2 done.\n\nKind:\n- x.txt\n\nFormat:\n- y.heic\n- z.raw");
        assert_eq!(copied("", &[("Kind:", &a)]), "Kind:\n- x.txt");
    }

    /// The names of a list start from the deepest folder that holds everything pasted (Piero, 23/12:
    /// `viaggio/Moth.jpg`, not its whole path), whole in Copy; made-up paths.
    #[test]
    fn named_from_the_folder_pasted_on() {
        for (paths, top) in [
            (&["/home/demo/viaggio/"][..], "/home/demo/"),
            (&["/home/demo/viaggio/", "/home/demo/a.jpg"], "/home/demo/"),
            (&["/home/demo/viaggio/a.jpg", "/home/demo/b/c/d.jpg"], "/home/demo/"),
            // Not the start of a name: "ab" and "ac" are in "x".
            (&["x/ab/1.jpg", "x/ac/1.jpg"], "x/"),
            (&["a.jpg"], ""),
            (&["a/1.jpg", "b/1.jpg"], ""),
            (&["/a", "/b/c"], "/"),
            (&[r"C:\Foto\In\x.jpg", r"C:\Foto\y.jpg"], r"C:\Foto\"),
            (&[r"C:\x.jpg", r"E:\y.jpg"], ""),
            (&[], ""),
        ] {
            assert_eq!(common_folder(paths.iter().copied()), top, "{paths:?}");
        }
        let it = I18n::new("it");
        let entries = ["/home/demo/viaggio/Moth.jpg", "/altrove/b.jpg"].map(|path| Entry::below("/home/demo/", path)).into_iter().collect();
        let n = told(&it, String::new(), ["In B.", "In /A/B/."], vec![Part::of(&it, "copy-failed-heading", "copy-failed-why", entries)]);
        assert_eq!(plain(&n.text), "In B.\n\n2 elementi non copiati\n- /altrove/b.jpg\n- viaggio/Moth.jpg\n\nGli originali sono rimasti dov'erano.");
        assert_eq!(n.copy.unwrap(), "In /A/B/.\n\n2 elementi non copiati\n- /altrove/b.jpg\n- /home/demo/viaggio/Moth.jpg\n\nGli originali sono rimasti dov'erano.");
        // Nothing left out: Copy still has the whole folder.
        assert_eq!(told(&it, String::new(), ["In B.", "In /A/**B**/."], Vec::new()).copy.as_deref(), Some("In /A/B/."));
    }

    /// Only a name that starts or ends with a space is in quotes, in the list and in Copy: its own,
    /// a folder's before the "/", and one at the start of the line. Made-up names.
    #[test]
    fn a_space_at_the_ends_of_a_name_is_seen() {
        let en = I18n::new("en");
        let list = |path: &str| {
            let n = told(&en, String::new(), [""; 2], vec![Part::of(&en, "name-refused-heading", "", vec![Entry::below("/demo/", path)])]);
            let last = |text: String| text.lines().last().unwrap().to_string();
            [last(plain(&n.text)), last(n.copy.unwrap())]
        };
        assert_eq!(list("/demo/trip/foto.jpg "), ["- \"trip/foto.jpg \"", "- \"/demo/trip/foto.jpg \""]);
        assert_eq!(list("/demo/trip/ foto.jpg"), ["- \"trip/ foto.jpg\"", "- \"/demo/trip/ foto.jpg\""]);
        assert_eq!(list(" album/"), ["- \" album/\""; 2]);
        assert_eq!(list("trip/album /"), ["- \"trip/album /\""; 2]);
        assert_eq!(list("my trip/my foto.jpg"), ["- my trip/my foto.jpg"; 2]);
    }

    /// A line added to a part comes under its sentence, or alone after the names when the part has
    /// none: one blank line before it, in Copy too.
    #[test]
    fn a_line_added_to_a_part_without_a_sentence() {
        let en = I18n::new("en");
        for (why, sentence) in [("", ""), ("copy-failed-why", "The original stayed where it was.\n")] {
            let part = Part::named(&en, "copy-failed-heading", why, &["a.jpg".to_string()]).because(Some("Made up.".into()));
            let n = told(&en, String::new(), ["x", "x"], vec![part]);
            let want = format!("x\n\n1 item not copied\n- a.jpg\n\n{sentence}Made up.");
            assert_eq!((plain(&n.text), n.copy.unwrap()), (want.clone(), want));
        }
    }

    /// D441: files a heading counts without their names are in "and N more", with the names not shown
    /// in the window, alone in Copy; with none the list is as before. Made-up names.
    #[test]
    fn files_without_a_name_are_counted() {
        let it = I18n::new("it");
        let last = |n: usize, files: usize| {
            let part = Part::named(&it, "copy-failed-heading", "", &names(n)).counting(Some("Made up".into()), files);
            let n = told(&it, String::new(), [""; 2], vec![part]);
            assert!(n.text.starts_with("**Made up**\n- "), "{}", n.text);
            [plain(&n.text), n.copy.unwrap()].map(|said| (said.matches("\n- ").count(), said.lines().last().unwrap().to_string()))
        };
        assert_eq!(last(3, 49), [(4, "- e altri 46".to_string()), (4, "- e altri 46".to_string())]);
        assert_eq!(last(13, 59), [(11, "- e altri 49".to_string()), (14, "- e altri 46".to_string())]);
        assert_eq!(last(3, 4), [(4, "- e un altro".to_string()), (4, "- e un altro".to_string())]);
        assert_eq!(last(3, 3), [(3, "- dir_3/a*3.jpg".to_string()), (3, "- dir_3/a*3.jpg".to_string())]);
        assert_eq!(last(13, 13), [(11, "- e altri 3".to_string()), (13, "- dir_13/a*13.jpg".to_string())]);
        // No heading of its own: the part as it was.
        let n = told(&it, String::new(), [""; 2], vec![Part::named(&it, "copy-failed-heading", "", &names(2)).counting(None, 9)]);
        assert!(n.text.starts_with("**2 elementi non copiati**\n- ") && !n.text.contains("altri"), "{}", n.text);
    }

    /// The pictures left out of a turn in the grid: a part under each heading with its count, an
    /// empty one left out, ten names each at most, in their order; Copy has them all. With
    /// nothing left out, the message of what was done, without the triangle.
    #[test]
    fn left_out_of_a_turn() {
        let (en, it) = (I18n::new("en"), I18n::new("it"));
        let large: Vec<String> = names(12).into_iter().rev().collect();
        let n = turned(&en, "Rotated".into(), "**12** done.", &[], &large, &[]);
        assert!(n.warning && n.title == "Rotated");
        assert!(plain(&n.text).starts_with("12 done.\n\n12 images too large for the memory of this computer, left out\n- dir_1/a*1.jpg\n- dir_2/a*2.jpg\n") && !n.text.contains("animated"), "{}", n.text);
        assert!(n.text.ends_with("\n- and 2 more") && n.text.contains("**12 images too large"), "{}", n.text);
        let copy = n.copy.unwrap();
        assert!(copy.starts_with("12 done.\n\n12 images too large for the memory of this computer, left out\n- dir_1/a*1.jpg") && copy.ends_with("- dir_11/a*11.jpg\n- dir_12/a*12.jpg"), "{copy}");
        let both = turned(&it, "Immagini ruotate".into(), "**2 immagini** ruotate.", &["b.gif".into(), "a.png".into()], &["c.cr3".into()], &[]);
        assert_eq!(plain(&both.text), "2 immagini ruotate.\n\n2 immagini saltate\n- a.png\n- b.gif\n\nSono animate, sono foto in movimento o hanno una mappa di profondità: Salva non le riscrive.\n\n1 immagine troppo grande per la memoria di questo computer, esclusa\n- c.cr3");
        let one = turned(&en, String::new(), "x", &["a.gif".into()], &[], &[]);
        assert_eq!(plain(&one.text), "x\n\n1 image skipped\n- a.gif\n\nIt is animated, is a motion photo or carries a depth map: Save does not write it again.");
        assert_eq!(plain(&turned(&en, String::new(), "x", &["a.gif".into(), "b.gif".into()], &[], &[]).text).lines().last(), Some("They are animated, are motion photos or carry a depth map: Save does not write them again."));
        // Pictures in Italian: "e altre", "e un'altra" (Piero, 21/11). The sentence of a part comes
        // after its names, a blank line between them and before the next part; a part without a
        // sentence ends with its names, here the too large ones, the last thing in the window.
        let why = "Sono animate, sono foto in movimento o hanno una mappa di profondità: Salva non le riscrive.";
        let two = turned(&it, String::new(), "x", &names(15), &names(11), &[]).text;
        assert!(two.contains(&format!("\n- e altre 5\n\n{why}\n\n**11 immagini troppo grandi")) && two.ends_with("\n- e un'altra"), "{two}");
        let alone = turned(&it, String::new(), "x", &names(15), &[], &[]).text;
        assert!(alone.ends_with(&format!("\n- e altre 5\n\n{why}")), "{alone}");
        let none = turned(&en, "Rotated".into(), "**3** done.", &[], &[], &[]);
        assert!(!none.warning && none.copy.is_none() && none.text == "**3** done.");
    }

    /// P267: the pictures a phone gone left not turned are counted under why, said once on top; none is
    /// listed with it. One left out for a reason of its own is.
    #[test]
    fn a_phone_gone_is_said_once() {
        let it = I18n::new("it");
        let gone = |name: &str| (name.to_string(), (crate::mtp::DISCONNECTED, "device disconnected".to_string()));
        let top = "Il telefono è stato scollegato.\n\n1 immagine ruotata.\n\n2 file non fatti: il lavoro è stato fermato.";
        let n = turned(&it, "Immagini ruotate".into(), "**1 immagine** ruotata.", &[], &[], &[gone("b.png"), gone("c.png")]);
        assert!(n.warning && n.text.starts_with("**Il telefono"), "{}", n.text);
        assert_eq!((n.title.as_str(), plain(&n.text).as_str()), ("Salvataggio interrotto", top));
        let n = turned(&it, "Immagini ruotate".into(), "**1 immagine** ruotata.", &[], &["huge.cr3".into()], &[gone("b.png"), gone("c.png")]);
        assert_eq!(plain(&n.text), format!("{top}\n\n1 immagine troppo grande per la memoria di questo computer, esclusa\n- huge.cr3"));
    }

    /// Piero, 27/12: a video that failed in a turn from the grid is named once, in the window and in
    /// Copy, whatever error it is: its own sentence with the name (`ffmpeg_files::failed`, a video that
    /// holds no rotation, FFmpeg missing), or what the system said. Made-up name.
    #[test]
    fn a_failed_file_is_named_once() {
        let (name, code) = ("video.mkv", if cfg!(windows) { 433 } else { 19 });
        let unplugged = format!("write, context: {{ path: .{name}.eyecansee-new }} => made up (os error {code})");
        let cases = [
            (crate::ffmpeg_files::failed(name, crate::fault::JOB_UNREADABLE.to_string()), ["the file is damaged or cannot be read", "il file è rovinato o non si legge"]),
            (crate::ffmpeg_files::failed(name, "made up".to_string()), ["unexpected error", "errore imprevisto"]),
            (crate::ffmpeg_files::failed(name, unplugged.clone()), ["the disk was disconnected", "il disco è stato scollegato"]),
            (("error-detail", unplugged), ["the disk was disconnected", "il disco è stato scollegato"]),
            ((crate::batch::SKIP_VIDEO, name.to_string()), ["a video, and FFmpeg is missing.", "è un video e manca FFmpeg."]),
            ((crate::video_turn::NO_ROTATION, name.to_string()), ["only MP4, MOV, MKV and WebM videos can be rotated this way. To rotate it, use Convert…", "così si ruotano solo i video MP4, MOV, MKV e WebM. Per ruotarlo usa Converti…"]),
        ];
        for (error, words) in cases {
            for ((lang, heading), why) in [("en", "1 error"), ("it", "1 errore")].into_iter().zip(words) {
                let n = turned(&I18n::new(lang), "Title".into(), "Done.", &[], &[], &[(name.to_string(), error.clone())]);
                let said = format!("Done.\n\n{heading}\n- {name}: {why}");
                // What the system said is a sentence in Copy.
                let copy = if error.0 == "error-detail" { format!("{said}.") } else { said.clone() };
                assert_eq!((plain(&n.text), n.copy), (said, Some(copy)), "{lang} {error:?}");
            }
        }
        // Only its own name, at the start, in quotes or not.
        assert_eq!((past_name("a.mkv", "a.mkv.old: x"), past_name("a.mkv", "of a.mkv: x")), ("a.mkv.old: x", "of a.mkv: x"));
        assert_eq!((past_name("a.mkv", "\"a.mkv\": x"), past_name("a.mkv", "\"a.mkv\" is not there")), ("x", "\"a.mkv\" is not there"));
    }

    /// A message with parts (`told`), as the end of an export has it: the heading of each part in
    /// bold with its count, the names in their natural order whatever order they came in, why after
    /// a name, "and N more" as the last item, the sentence after them; an empty part left
    /// out; the triangle. Copy with every name and the whole reasons, without Markdown.
    #[test]
    fn parts_under_their_headings() {
        let it = I18n::new("it");
        let failed = vec![
            Entry { name: "senza-bin.gltf".into(), why: "manca il file senza-bin.bin".into(), whole: Some("Impossibile aprire senza-bin.gltf: Manca il file con i dati del modello: senza-bin.bin".into()) },
            Entry { name: "Dati_rovinati.gltf".into(), why: String::new(), whole: Some("Impossibile aprire Dati_rovinati.gltf (bad *base64*)".into()) },
        ];
        let again: Vec<String> = ["nodo-doppio-10.gltf", "nodo-doppio-02.gltf", "nodo-doppio.gltf"].into_iter().map(String::from).chain((3..=9).rev().map(|i| format!("nodo-doppio-0{i}.gltf"))).chain(["nodo-doppio-12.gltf".to_string(), "nodo-doppio-11.gltf".to_string()]).collect();
        let parts = vec![Part::of(&it, "model-export-failed-heading", "", failed), Part::named(&it, "model-export-failed-heading", "", &[]), Part::named(&it, "model-export-again-heading", "model-export-again-why", &again)];
        let n = told(&it, "Esportazione finita".into(), [""; 2], parts);
        assert!(n.warning && n.title == "Esportazione finita");
        let blocks: Vec<&str> = n.text.split("\n\n").collect();
        assert_eq!(blocks.len(), 3, "{}", n.text);
        assert_eq!(blocks[0], format!("**2 modelli non esportati**\n- {}\n- {}: manca il file senza\\-bin\\.bin", md("Dati_rovinati.gltf"), md("senza-bin.gltf")));
        let shown: Vec<String> = [String::new()].into_iter().chain((2..=10).map(|i| format!("-{i:02}"))).map(|i| format!("- {}", md(&format!("nodo-doppio{i}.gltf")))).collect();
        let why = "Ripetevano una loro parte in un modo che glTF non permette: nei file nuovi c'è una volta sola.";
        assert_eq!(blocks[1], format!("**12 modelli esportati con una modifica**\n{}\n- e altri 2", shown.join("\n")));
        assert_eq!(blocks[2], why);
        let copy = n.copy.unwrap();
        let all: Vec<String> = [String::new()].into_iter().chain((2..=12).map(|i| format!("-{i:02}"))).map(|i| format!("- nodo-doppio{i}.gltf")).collect();
        assert_eq!(copy, format!("2 modelli non esportati\n- Impossibile aprire Dati_rovinati.gltf (bad *base64*)\n- Impossibile aprire senza-bin.gltf: Manca il file con i dati del modello: senza-bin.bin\n\n12 modelli esportati con una modifica\n{}\n\n{why}", all.join("\n")));
        // One name: the singular; what was done first, as it was written.
        let one = told(&I18n::new("en"), "Export finished".into(), ["**3** done."; 2], vec![Part::named(&I18n::new("en"), "model-export-again-heading", "", &["a\nb.gltf".to_string()])]);
        assert_eq!(one.text, format!("**3** done.\n\n**1 model exported with a change**\n- a\u{FFFD}b{}", md(".gltf")));
        assert_eq!(one.copy.as_deref(), Some("3 done.\n\n1 model exported with a change\n- a\u{FFFD}b.gltf"));
        // Nothing to list: the message of what was done, without the triangle.
        let none = told(&it, "Titolo".into(), ["Fatto."; 2], vec![Part::named(&it, "model-export-again-heading", "", &[])]);
        assert!(!none.warning && none.copy.is_none() && none.text == "Fatto.");
    }
}
