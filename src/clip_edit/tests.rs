use eframe::egui::{self, Event};

use super::*;
use crate::source::Store;

fn clip(paths: &[&str], cut: bool) -> Clip {
    let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
    let text = paths.iter().map(|p| format!("/home/a/{p}")).collect::<Vec<_>>().join("\n");
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root("/")).unwrap());
    Clip { op, base: "/".into(), paths, cut, text }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|p| p.to_string()).collect()
}

/// The items taken out leave the list and their lines leave the text written to the clipboard;
/// the cut stays a cut; nothing left, no copy.
#[test]
fn items_taken_out_of_a_copy() {
    let c = clip(&["a.jpg", "b.jpg", "c.jpg"], true);
    let left = without(&c, &s(&["b.jpg"]), |_| unreachable!("the lines pair with the paths")).unwrap();
    assert_eq!(left.paths, s(&["a.jpg", "c.jpg"]));
    assert_eq!(left.text, "/home/a/a.jpg\n/home/a/c.jpg");
    assert!(left.cut && left.base == "/");
    assert!(transfer::on_clipboard(&left.text, "/home/a/a.jpg\n/home/a/c.jpg\n"), "Ctrl+V pastes what is left");
    assert!(without(&c, &s(&["a.jpg", "b.jpg", "c.jpg"]), |_| String::new()).is_none());
    assert_eq!(without(&c, &s(&["x.jpg"]), |_| String::new()).unwrap().paths.len(), 3, "an item not in the copy changes nothing");
    // A name with a line break: the text is written again from the paths left.
    let mut odd = clip(&["a.jpg", "b\nc.jpg"], false);
    odd.text = "/home/a/a.jpg\n/home/a/b\nc.jpg".into();
    let left = without(&odd, &s(&["a.jpg"]), |p| format!("/home/a/{p}")).unwrap();
    assert_eq!(left.text, "/home/a/b\nc.jpg");
}

/// "Take this file out" only on an item with the mark; "Take the N selected out" with more than
/// one of the selected in the copy, and not when they are the whole copy.
#[test]
fn right_click_items_by_the_marks() {
    let c = clip(&["a.jpg", "b.jpg", "c.jpg", "d.jpg"], false);
    let menu = |clicked: &str, chosen: &[&str]| menu_counts(Some(&c), "/", clicked, &s(chosen));
    assert_eq!(menu("b.jpg", &["a.jpg", "b.jpg", "c.jpg", "d.jpg"]), (true, None), "the whole copy selected");
    assert_eq!(menu("b.jpg", &["b.jpg"]), (true, None));
    assert_eq!(menu("b.jpg", &["b.jpg", "c.jpg"]), (true, Some(2)));
    assert_eq!(menu("b.jpg", &["b.jpg", "c.jpg", "x.jpg"]), (true, Some(2)), "only those with the mark counted");
    assert_eq!(menu("x.jpg", &["x.jpg"]), (false, None), "no mark, no item");
    assert_eq!(menu("x.jpg", &["x.jpg", "b.jpg", "c.jpg"]), (false, None));
    assert_eq!(menu_counts(Some(&c), "mtp://phone/", "b.jpg", &s(&["b.jpg", "c.jpg"])), (false, None), "another place");
    assert_eq!(menu_counts(None, "/", "b.jpg", &s(&["b.jpg"])), (false, None));
}

/// Why the entries are greyed out, said in both languages.
#[test]
fn greyed_with_why() {
    assert_eq!(take_out_id(true, true, false, None), Some("tb-off-viewer"));
    assert_eq!(take_out_id(false, false, false, None), Some("off-clip-empty"));
    assert_eq!(take_out_id(false, false, false, Some(0)), Some("off-clip-empty"));
    assert_eq!(take_out_id(false, true, true, None), Some("off-undo-busy"), "a paste under way, or asking about a name");
    assert_eq!(take_out_id(false, true, false, Some(0)), Some("off-clip-none-chosen"));
    assert_eq!(take_out_id(false, true, false, Some(2)), None);
    assert_eq!(take_out_id(false, true, false, None), None);
    for code in ["en", "it"] {
        let i18n = crate::i18n::I18n::new(code);
        for id in ["off-clip-empty", "off-clip-none-chosen"] {
            assert_ne!(i18n.t(id), id, "{code}: {id}");
        }
        for cut in ["yes", "no"] {
            for id in ["menu-take-out-file", "menu-take-out-folder", "menu-take-out-n", "menu-take-out-chosen", "menu-take-out-all", "status-taken-out", "status-clip-from"] {
                let text = i18n.t_args(id, &[("cut", cut), ("n", "5"), ("dir", "/Foto/Mare")]);
                assert!(text != id && !text.contains('{'), "{code} {cut}: {id} = {text}");
            }
        }
    }
}

/// Point 6: the clipboard read for a paste holds something else, or an image: the copy is stale.
#[test]
fn clipboard_of_another_program() {
    let c = clip(&["a.jpg", "b.jpg"], false);
    assert!(!stale(&c.text, &[]));
    assert!(!stale(&c.text, &[Event::Paste(c.text.clone())]));
    assert!(!stale(&c.text, &[Event::Paste(format!("{}\n", c.text))]));
    assert!(stale(&c.text, &[Event::Paste("some text copied elsewhere".into())]));
    let img = egui::ColorImage::filled([2, 2], egui::Color32::RED);
    assert!(stale(&c.text, &[Event::PasteImage(std::sync::Arc::new(img))]));
    assert!(!stale(&c.text, &[Event::Copy, Event::Text("x".into())]));
}
