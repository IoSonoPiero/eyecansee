//! The rules of `text` and `find`, on pages written here as PDFium gives them.

use super::*;

/// A page as PDFium gives it: `\u{2}` is the hyphen at the end of a line, `\r\n` and `|` (a space)
/// are generated.
fn page(s: &str) -> Vec<Ch> {
    let raw: Vec<(u32, bool, bool)> = s
        .chars()
        .map(|c| match c {
            '\r' | '\n' => (c as u32, true, false),
            '|' => (32, true, false),
            '\u{2}' => (2, false, true),
            c => (c as u32, false, false),
        })
        .collect();
    from_pdfium(&raw)
}

const ALL: Options = Options { ignore_case: true, ignore_accents: true, join_hyphens: true, whole_words: false };
const NONE: Options = Options { ignore_case: false, ignore_accents: false, join_hyphens: false, whole_words: false };

/// The words found, as the page's text of each range.
fn found(p: &[Ch], query: &str, o: Options) -> Vec<String> {
    find(p, query, o, usize::MAX).into_iter().map(|(s, n)| text(p, s as usize, (s + n) as usize)).collect()
}

#[test]
fn flags_are_read() {
    assert_eq!(Options::from_flags(0), Some(NONE));
    assert_eq!(Options::from_flags(7), Some(ALL));
    assert!(Options::from_flags(8).is_some_and(|o| o.whole_words));
    // A flag of a newer EyeCanSee is not ignored.
    assert_eq!(Options::from_flags(16), None);
    assert_eq!(Options::from_flags(u32::MAX), None);
}

#[test]
fn the_text_to_copy() {
    let p = page("Una parola inter\u{2}nazionale\r\nseconda|riga\r\nfine");
    assert_eq!(text(&p, 0, usize::MAX), "Una parola internazionale\nseconda riga\nfine");
    // A part of it, by the indices of `chars`; past the end is the end.
    assert_eq!(text(&p, 4, 10), "parola");
    assert_eq!(text(&p, 11, 17), "inter");
    assert_eq!(text(&p, 36, 9999), "riga\nfine");
    assert_eq!(text(&p, 9999, 5), "");
    // A hyphen PDFium followed by a line end anyway, a lone \r, a soft hyphen, control characters.
    let p = page("a\u{2}\r\nb\rc\u{AD}d\u{0}e\tf");
    assert_eq!(text(&p, 0, usize::MAX), "ab\ncde\tf");
}

#[test]
fn pairs_of_halves_are_one_character() {
    // 𝐀 (U+1D400) as UTF-16, as PDFium gives it (`characters_past_the_basic_plane`), then half a pair.
    let raw = [(0xD835, false, false), (0xDC00, false, false), (b'x' as u32, false, false), (0xD835, false, false), (0x110000, false, false)];
    let p = from_pdfium(&raw);
    assert_eq!(p.len(), 5, "one for each of PDFium's characters");
    assert_eq!((p[0].code(), p[1].code(), p[1].flags()), (0x1D400, 0, CONTINUED));
    assert_eq!(text(&p, 0, 5), "𝐀x\u{FFFD}\u{FFFD}");
    // A match ends after the second half.
    assert_eq!(find(&p, "𝐀", NONE, 9), [(0, 2)]);
}

#[test]
fn case_and_accents() {
    let p = page("Perché no? PERCHÉ sì. Perche forse. E così È così");
    assert_eq!(found(&p, "perche", ALL), ["Perché", "PERCHÉ", "Perche"]);
    assert!(found(&p, "perche", Options { ignore_accents: true, ..NONE }).is_empty(), "case counted");
    assert_eq!(found(&p, "Perche", Options { ignore_accents: true, ..NONE }), ["Perché", "Perche"]);
    assert_eq!(found(&p, "perché", Options { ignore_case: true, ..NONE }), ["Perché", "PERCHÉ"]);
    assert_eq!(found(&p, "Perché", NONE), ["Perché"]);
    // With accents counted «perche» does not find «perché», nor «e» «é».
    assert_eq!(found(&p, "Perche", NONE), ["Perche"]);
    assert_eq!(found(&p, "è così", ALL), ["E così", "È così"]);
    assert_eq!(found(&p, "cosi", ALL).len(), 2);
    assert!(found(&p, "cosi", Options { ignore_case: true, ..NONE }).is_empty());
}

#[test]
fn accents_apart_or_together() {
    // «é» as one character, or «e» and the accent as two: the same word either way.
    let one = page("perché");
    let two = page("perche\u{301}");
    for p in [&one, &two] {
        assert_eq!(found(p, "perché", NONE).len(), 1);
        assert_eq!(found(p, "perche\u{301}", NONE).len(), 1);
        assert!(found(p, "perche", NONE).is_empty(), "accents counted");
        assert_eq!(found(p, "perche", ALL).len(), 1);
    }
    // The range covers the accent written apart.
    assert_eq!(find(&two, "perche", ALL, 9), [(0, 7)]);
}

#[test]
fn a_word_broken_at_the_end_of_a_line() {
    let p = page("la cooperazione inter\u{2}nazionale è");
    assert_eq!(find(&p, "internazionale", ALL, 9), [(16, 15)]);
    assert_eq!(found(&p, "internazionale", ALL), ["internazionale"]);
    // Without the flag the hyphen is a hyphen.
    assert!(find(&p, "internazionale", NONE, 9).is_empty());
    assert_eq!(find(&p, "inter-nazionale", NONE, 9), [(16, 15)]);
    // A soft hyphen is never there.
    assert_eq!(found(&page("inter\u{AD}nazionale"), "internazionale", NONE).len(), 1);
}

#[test]
fn spaces_and_line_ends_are_one_space() {
    let p = page("fine della\r\nriga  e   oltre\u{A0}qui");
    assert_eq!(found(&p, "della riga", NONE), ["della\nriga"]);
    assert_eq!(found(&p, "  riga e oltre qui ", NONE), ["riga  e   oltre\u{A0}qui"]);
    assert!(find(&p, "   ", ALL, 9).is_empty(), "an empty query finds nothing");
    assert!(find(&p, "", ALL, 9).is_empty());
}

#[test]
fn ligatures_and_wide_letters() {
    // ﬁ (U+FB01) and ﬃ as one character each, a full-width A.
    let p = page("il \u{FB01}ore dell'u\u{FB03}cio \u{FF21}");
    assert_eq!(found(&p, "fiore", ALL), ["\u{FB01}ore"]);
    assert_eq!(found(&p, "ufficio", NONE), ["u\u{FB03}cio"]);
    assert_eq!(found(&p, "a", Options { whole_words: true, ..ALL }), ["\u{FF21}"]);
}

#[test]
fn matches_do_not_overlap_and_stop_at_max() {
    let p = page("aaaa");
    assert_eq!(find(&p, "aa", NONE, 9), [(0, 2), (2, 2)]);
    assert_eq!(find(&p, "a", NONE, 3).len(), 3);
}

#[test]
fn whole_words() {
    let p = page("casa, cas cassa (cas) cas");
    let w = Options { whole_words: true, ..ALL };
    assert_eq!(find(&p, "cas", w, 9), [(6, 3), (17, 3), (22, 3)]);
    assert_eq!(find(&p, "cas", ALL, 9).len(), 5);
    // A query that starts or ends with no letter has no edge there.
    assert_eq!(found(&p, "(cas", w), ["(cas"]);
    // An accent written apart is part of the word, and of the range.
    assert_eq!(find(&page("cafe\u{301} bar"), "cafe", w, 9), [(0, 5)]);
}

#[test]
fn other_writings() {
    let p = page("東京と北京 Ελλάδα ΟΔΟΣ οδος");
    assert_eq!(find(&p, "北京", ALL, 9), [(3, 2)]);
    assert_eq!(found(&p, "ελλαδα", ALL), ["Ελλάδα"]);
    // The final sigma is a sigma.
    assert_eq!(found(&p, "οδος", ALL), ["ΟΔΟΣ", "οδος"]);
}

#[test]
fn punctuation_as_typed() {
    let p = page("dell\u{2019}anno \u{201C}uno\u{201D} 1990\u{2013}2000 \u{2212}5");
    assert_eq!(found(&p, "dell'anno", NONE), ["dell\u{2019}anno"]);
    assert_eq!(found(&p, "\"uno\"", NONE), ["\u{201C}uno\u{201D}"]);
    assert_eq!(found(&p, "1990-2000", NONE).len(), 1);
    assert_eq!(found(&p, "-5", NONE).len(), 1);
}

#[test]
fn marks_that_are_not_accents_stay() {
    // The dakuten makes «が» from «か»: not an accent.
    let p = page("がぎ かき");
    assert_eq!(find(&p, "かき", ALL, 9), [(3, 2)]);
    assert_eq!(find(&p, "がぎ", ALL, 9), [(0, 2)]);
    // A vowel sign of Devanagari is part of the word.
    assert!(find(&page("कि"), "क", Options { whole_words: true, ..ALL }, 9).is_empty());
}
