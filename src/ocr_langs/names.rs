//! The names of the languages and of the alphabets, in the program's language, and the filter of their
//! list. The names are in `locales/`, an id for each code.

use crate::i18n::I18n;
use crate::name_match::{self, Pattern};

/// The start of the code of an alphabet: `script-Latin`.
pub(super) const SCRIPT: &str = "script-";

/// The languages of the release "ocr", by Tesseract's codes; not `osd` (the turned pages, with the
/// engine) nor `equ` (finds the formulas, reads nothing).
const LANGUAGES: &[&str] = &[
    "afr", "amh", "ara", "asm", "aze", "aze_cyrl", "bel", "ben", "bod", "bos", "bre", "bul", "cat", "ceb", "ces",
    "chi_sim", "chi_sim_vert", "chi_tra", "chi_tra_vert", "chr", "cos", "cym", "dan", "deu", "deu_latf", "div", "dzo",
    "ell", "eng", "enm", "epo", "est", "eus", "fao", "fas", "fil", "fin", "fra", "frm", "fry", "gla", "gle", "glg",
    "grc", "guj", "hat", "heb", "hin", "hrv", "hun", "hye", "iku", "ind", "isl", "ita", "ita_old", "jav", "jpn",
    "jpn_vert", "kan", "kat", "kat_old", "kaz", "khm", "kir", "kmr", "kor", "kor_vert", "lao", "lat", "lav", "lit",
    "ltz", "mal", "mar", "mkd", "mlt", "mon", "mri", "msa", "mya", "nep", "nld", "nor", "oci", "ori", "pan", "pol",
    "por", "pus", "que", "ron", "rus", "san", "sin", "slk", "slv", "snd", "spa", "spa_old", "sqi", "srp", "srp_latn",
    "sun", "swa", "swe", "syr", "tam", "tat", "tel", "tgk", "tha", "tir", "ton", "tur", "uig", "ukr", "urd", "uzb",
    "uzb_cyrl", "vie", "yid", "yor",
];

/// The alphabets, each for all the languages written with it.
const SCRIPTS: &[&str] = &[
    "script-Arabic", "script-Armenian", "script-Bengali", "script-Canadian_Aboriginal", "script-Cherokee",
    "script-Cyrillic", "script-Devanagari", "script-Ethiopic", "script-Fraktur", "script-Georgian", "script-Greek",
    "script-Gujarati", "script-Gurmukhi", "script-HanS", "script-HanS_vert", "script-HanT", "script-HanT_vert",
    "script-Hangul", "script-Hangul_vert", "script-Hebrew", "script-Japanese", "script-Japanese_vert", "script-Kannada",
    "script-Khmer", "script-Lao", "script-Latin", "script-Malayalam", "script-Myanmar", "script-Oriya",
    "script-Sinhala", "script-Syriac", "script-Tamil", "script-Telugu", "script-Thaana", "script-Thai",
    "script-Tibetan", "script-Vietnamese",
];

/// Other words the filter finds a language by, already without capitals and accents: in Italian the two
/// have their years in place of "medio" (Piero, 1/1/2027).
const WORDS: &[(&str, &str)] = &[("enm", "medio medievale"), ("frm", "medio medievale")];

/// A language or an alphabet of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Named {
    pub(crate) code: &'static str,
    pub(crate) name: String,
}

/// Every language, then every alphabet.
pub(crate) fn codes() -> impl Iterator<Item = &'static str> {
    LANGUAGES.iter().chain(SCRIPTS).copied()
}

/// The languages by name, in alphabetical order.
pub(crate) fn languages(i18n: &I18n) -> Vec<Named> {
    sorted(i18n, LANGUAGES)
}

/// The alphabets by name, in alphabetical order: a list of their own after the languages (Piero,
/// 1/1/2027).
pub(crate) fn alphabets(i18n: &I18n) -> Vec<Named> {
    sorted(i18n, SCRIPTS)
}

fn sorted(i18n: &I18n, codes: &[&'static str]) -> Vec<Named> {
    let mut names: Vec<Named> = codes.iter().map(|&code| Named { code, name: name(i18n, code) }).collect();
    names.sort_by_cached_key(|n| name_match::fold(&n.name));
    names
}

/// The name of `code` in its own list, unique there; the code itself when it is not one of ours.
pub(crate) fn name(i18n: &I18n, code: &str) -> String {
    if !LANGUAGES.contains(&code) && !SCRIPTS.contains(&code) {
        return code.to_string();
    }
    let id = code.to_ascii_lowercase().replace('_', "-");
    i18n.t(&if code.starts_with(SCRIPT) { format!("ocr-{id}") } else { format!("ocr-lang-{id}") })
}

/// The name of `code` where languages and alphabets are together, unique among all: "Alphabet: Greek".
pub(crate) fn name_anywhere(i18n: &I18n, code: &str) -> String {
    let name = name(i18n, code);
    if SCRIPTS.contains(&code) { i18n.t_args("ocr-alphabet", &[("name", &name)]) } else { name }
}

/// Those of `names` that `text` finds, all of them when it is empty: in the name as the filter of the
/// grid does (capitals and accents do not count), at the start of the code (`ita`, `latin`), or in its
/// `WORDS`.
pub(crate) fn filtered<'a>(names: &'a [Named], text: &str) -> Vec<&'a Named> {
    let (within, start) = (Pattern::filter(text.trim()), Pattern::jump(text.trim()));
    let words = |code: &str| WORDS.iter().find(|w| w.0 == code).is_some_and(|w| within.matches(w.1));
    names.iter().filter(|n| within.matches(&n.name) || start.matches(n.code.strip_prefix(SCRIPT).unwrap_or(n.code)) || words(n.code)).collect()
}
