//! The few pieces of PDF's syntax the engine writes with (engine 1.3, the layers): a dictionary
//! as it is written, split into its keys and the bytes of their values, and written again with
//! some keys left out or added; the values are copied byte for byte, so that what is not changed
//! stays as the file had it.

use std::borrow::Cow;
use std::collections::HashSet;

/// The deepest nesting of arrays and dictionaries followed: past it, not a dictionary we write.
const DEPTH: usize = 64;

fn white(b: u8) -> bool {
    matches!(b, b'\0' | b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
}

fn delimiter(b: u8) -> bool {
    matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

/// Past the white space and the comments from `at`.
pub(crate) fn skip_white(raw: &[u8], mut at: usize) -> usize {
    while at < raw.len() {
        if white(raw[at]) {
            at += 1;
        } else if raw[at] == b'%' {
            while at < raw.len() && !matches!(raw[at], b'\n' | b'\r') {
                at += 1;
            }
        } else {
            break;
        }
    }
    at
}

/// The end of a regular token from `at` (a number, a keyword, a name's letters).
fn token_end(raw: &[u8], mut at: usize) -> usize {
    while at < raw.len() && !white(raw[at]) && !delimiter(raw[at]) {
        at += 1;
    }
    at
}

fn is_int(t: &[u8]) -> bool {
    !t.is_empty() && t.iter().all(u8::is_ascii_digit)
}

/// The end of the value that starts at `at` (white space skipped before it): a reference
/// `n g R` whole. None when there is none, or it is cut short.
pub(crate) fn value_end(raw: &[u8], at: usize) -> Option<usize> {
    value_end_in(raw, skip_white(raw, at), 0)
}

fn value_end_in(raw: &[u8], at: usize, depth: usize) -> Option<usize> {
    if depth > DEPTH {
        return None;
    }
    match *raw.get(at)? {
        b'<' if raw.get(at + 1) == Some(&b'<') => {
            let mut i = at + 2;
            loop {
                i = skip_white(raw, i);
                if raw.get(i..i + 2)? == b">>" {
                    return Some(i + 2);
                }
                i = value_end_in(raw, i, depth + 1)?;
            }
        }
        b'<' => raw[at..].iter().position(|&b| b == b'>').map(|p| at + p + 1),
        b'(' => {
            let (mut i, mut open) = (at + 1, 1);
            while open > 0 {
                match *raw.get(i)? {
                    b'\\' => i += 1,
                    b'(' => open += 1,
                    b')' => open -= 1,
                    _ => {}
                }
                i += 1;
            }
            Some(i)
        }
        b'[' => {
            let mut i = at + 1;
            loop {
                i = skip_white(raw, i);
                if *raw.get(i)? == b']' {
                    return Some(i + 1);
                }
                i = value_end_in(raw, i, depth + 1)?;
            }
        }
        b'/' => Some(token_end(raw, at + 1)),
        b if delimiter(b) => None,
        _ => {
            let end = token_end(raw, at);
            // `n g R`: two whole numbers and R.
            if is_int(&raw[at..end]) {
                let g = skip_white(raw, end);
                let g_end = token_end(raw, g);
                let r = skip_white(raw, g_end);
                if g_end > g && is_int(&raw[g..g_end]) && raw.get(r) == Some(&b'R') && token_end(raw, r) == r + 1 {
                    return Some(r + 1);
                }
            }
            (end > at).then_some(end)
        }
    }
}

/// The name `k`, as written without its slash, with each `#xx` as the byte it stands for (ISO 32000,
/// 7.3.5): `Rot#61te` is `Rotate`. A `#` without two hexadecimal digits stays.
pub(crate) fn name(k: &[u8]) -> Cow<'_, [u8]> {
    if !k.contains(&b'#') {
        return Cow::Borrowed(k);
    }
    let digit = |at: usize| k.get(at).and_then(|&b| char::from(b).to_digit(16));
    let (mut out, mut i) = (Vec::with_capacity(k.len()), 0);
    while i < k.len() {
        match (k[i], digit(i + 1), digit(i + 2)) {
            (b'#', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    Cow::Owned(out)
}

/// The entries of the dictionary written in `raw` (from `<<` to `>>`, white space around): each
/// key as written, without its slash, and its value's bytes. None when it is not one, or has the
/// same key twice (P30b.2, audit 30/12): which of the two counts, each program says its own.
pub(crate) fn entries(raw: &[u8]) -> Option<Vec<(&[u8], &[u8])>> {
    let mut i = skip_white(raw, 0);
    if raw.get(i..i + 2)? != b"<<" {
        return None;
    }
    i += 2;
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    loop {
        i = skip_white(raw, i);
        if raw.get(i..i + 2)? == b">>" {
            return Some(out);
        }
        if raw[i] != b'/' {
            return None;
        }
        let key_end = token_end(raw, i + 1);
        let at = skip_white(raw, key_end);
        let end = value_end_in(raw, at, 1)?;
        let key = &raw[i + 1..key_end];
        if !seen.insert(name(key)) {
            return None;
        }
        out.push((key, &raw[at..end]));
        i = end;
    }
}

/// The value of `key` in the dictionary `raw`, however it is written.
pub(crate) fn get<'a>(raw: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    entries(raw)?.into_iter().find(|(k, _)| name(k) == name(key)).map(|(_, v)| v)
}

/// The dictionary `raw` written again: without the keys `drop`, then the entries `add` (key
/// without its slash, value as written).
pub(crate) fn rewrite(raw: &[u8], drop: &[&[u8]], add: &[(&[u8], &[u8])]) -> Option<Vec<u8>> {
    let mut out = b"<<".to_vec();
    let gone: Vec<_> = drop.iter().chain(add.iter().map(|(a, _)| a)).map(|k| name(k)).collect();
    let kept = entries(raw)?.into_iter().filter(|(k, _)| !gone.contains(&name(k)));
    for (k, v) in kept.chain(add.iter().copied()) {
        out.extend_from_slice(b" /");
        out.extend_from_slice(k);
        out.push(b' ');
        out.extend_from_slice(v);
    }
    out.extend_from_slice(b" >>");
    Some(out)
}

/// The values of the array whose inside is `raw`, each as written. None when it is cut short, or
/// holds something that is no value.
pub(crate) fn items(raw: &[u8]) -> Option<Vec<&[u8]>> {
    let mut out = Vec::new();
    let mut i = skip_white(raw, 0);
    while i < raw.len() {
        let end = value_end_in(raw, i, 1)?;
        out.push(&raw[i..end]);
        i = skip_white(raw, end);
    }
    Some(out)
}

/// The object the value `v` refers to (`n g R`): its number and its generation.
pub(crate) fn reference(v: &[u8]) -> Option<(u32, i32)> {
    let text = std::str::from_utf8(v.strip_suffix(b"R")?).ok()?;
    let mut words = text.split(|c: char| c.is_ascii_whitespace() || c == '\0').filter(|w| !w.is_empty());
    let (n, g) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
    words.next().is_none().then_some((n, g))
}

/// Every object the value `raw` refers to, however deep; `None` when it is not followed.
pub(crate) fn references(raw: &[u8]) -> Option<Vec<(u32, i32)>> {
    let (mut out, mut i) = (Vec::new(), skip_white(raw, 0));
    while i < raw.len() {
        i = match raw[i] {
            b'[' | b']' => i + 1,
            _ if matches!(raw.get(i..i + 2), Some(b"<<" | b">>")) => i + 2,
            _ => {
                let end = value_end(raw, i)?;
                out.extend(reference(&raw[i..end]));
                end
            }
        };
        i = skip_white(raw, i);
    }
    Some(out)
}

/// Whether something in `raw`, a value as written, is a text. A comment may be taken for one.
pub(crate) fn has_text(raw: &[u8]) -> bool {
    let mut i = 0;
    while i < raw.len() {
        match raw[i] {
            b'<' if raw.get(i + 1) == Some(&b'<') => i += 2,
            b'(' | b'<' => return true,
            _ => i += 1,
        }
    }
    false
}

/// A whole number written as the value `v`.
pub(crate) fn int(v: &[u8]) -> Option<u64> {
    std::str::from_utf8(v).ok()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dictionary_split_and_written_again() {
        let raw = b"<</Type /Catalog/Pages 2 0 R /Lang(en \\) (x))/OCProperties<</D<</OFF[3 0 R 4 0 R]>>/OCGs[3 0 R]>> % note\r/N 12 /H <0A1B> /A [1 [2] <<>>] /T true>>";
        let e = entries(raw).unwrap();
        let keys: Vec<&[u8]> = e.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, [&b"Type"[..], b"Pages", b"Lang", b"OCProperties", b"N", b"H", b"A", b"T"]);
        assert_eq!(get(raw, b"Pages"), Some(&b"2 0 R"[..]));
        assert_eq!(get(raw, b"Lang"), Some(&b"(en \\) (x))"[..]));
        assert_eq!(get(raw, b"N"), Some(&b"12"[..]));
        let ocp = get(raw, b"OCProperties").unwrap();
        assert_eq!(get(get(ocp, b"D").unwrap(), b"OFF"), Some(&b"[3 0 R 4 0 R]"[..]));
        let again = rewrite(raw, &[&b"Lang"[..], b"N"], &[(&b"N"[..], &b"13"[..])]).unwrap();
        assert_eq!(get(&again, b"N"), Some(&b"13"[..]));
        assert_eq!(get(&again, b"Lang"), None);
        assert_eq!(get(&again, b"OCProperties"), Some(ocp));
        assert_eq!(entries(&again).unwrap().len(), 7);
        assert_eq!(int(b" 42 "), Some(42));
    }

    /// P30b.2 (audit 30/12): `#xx` in a key is the letter it stands for; a key that is there twice,
    /// however it is written, makes a dictionary that is not written again.
    #[test]
    fn a_key_is_the_same_however_it_is_written() {
        assert_eq!(get(b"<< /Rot#61te 90 >>", b"Rotate"), Some(&b"90"[..]));
        assert_eq!(get(b"<< /#52#6f#54ate 90 >>", b"RoTate"), Some(&b"90"[..]));
        assert_eq!(get(b"<< /Rotate 90 >>", b"Rot#61te"), Some(&b"90"[..]));
        // Not two hexadecimal digits: as written.
        assert_eq!(get(b"<< /A#g1 1 /B# 2 /C#4 3 >>", b"A#g1"), Some(&b"1"[..]));
        assert_eq!(rewrite(b"<< /Rot#61te 90 /T#20x 1 >>", &[], &[(&b"Rotate"[..], &b"0"[..])]), Some(b"<< /T#20x 1 /Rotate 0 >>".to_vec()));
        assert_eq!(rewrite(b"<< /Rot#61te 90 /B 1 >>", &[&b"Rotate"[..]], &[]), Some(b"<< /B 1 >>".to_vec()));
        for twice in [&b"<< /Rotate 90 /Rot#61te 0 >>"[..], b"<< /Rotate 90 /B 1 /Rotate 90 >>"] {
            assert!(entries(twice).is_none() && get(twice, b"Rotate").is_none() && rewrite(twice, &[], &[]).is_none());
        }
    }

    #[test]
    fn what_is_not_a_dictionary_is_none() {
        for bad in [&b"[1 2]"[..], b"<< /A", b"<< /A (open >>", b"<< A 1 >>", b"<< /A [1 2 >>", b""] {
            assert!(entries(bad).is_none(), "{}", String::from_utf8_lossy(bad));
        }
        let deep = format!("<< /A {}1{} >>", "[".repeat(100), "]".repeat(100));
        assert!(entries(deep.as_bytes()).is_none(), "too deep");
        // A number not followed by a reference's R stays a number.
        assert_eq!(get(b"<< /A 1 /B 2 0 R /C [4 5] >>", b"A"), Some(&b"1"[..]));
        assert_eq!(get(b"<< /A 1 /B 2 0 R /C [4 5] >>", b"B"), Some(&b"2 0 R"[..]));
    }

    #[test]
    fn a_text_is_seen_anywhere_in_a_value() {
        for with in [&b"(a)"[..], b"<0A>", b"<< /A <0A> >>", b"<</K[<</A<</B(x)>>>>]>>"] {
            assert!(has_text(with), "{}", String::from_utf8_lossy(with));
        }
        for without in [&b"<< /S /P /K [0 << /Type /OBJR /Obj 1 0 R >>] >>"[..], b"<</A<</B 1>>>>", b"3 0 R", b""] {
            assert!(!has_text(without), "{}", String::from_utf8_lossy(without));
        }
    }

    #[test]
    fn references_are_found_at_any_depth() {
        assert_eq!(references(b"<< /A 3 0 R /B [4 0 R (5 0 R) << /C 6 1 R >> 7] /D /E >>"), Some(vec![(3, 0), (4, 0), (6, 1)]));
        assert_eq!(references(b" 8 0 R"), Some(vec![(8, 0)]));
        assert_eq!(references(b"<< /A (open >>"), None);
    }

    #[test]
    fn an_array_split_and_its_references_read() {
        assert_eq!(items(b" 3 0 R 4\n0\tR null (a ] b) [1 2] << /A 1 >> % note\n"), Some(vec![&b"3 0 R"[..], b"4\n0\tR", b"null", b"(a ] b)", b"[1 2]", b"<< /A 1 >>"]));
        assert_eq!(items(b""), Some(Vec::new()));
        for bad in [&b"3 0 R ]"[..], b"(open", b"<< /A"] {
            assert_eq!(items(bad), None);
        }
        assert_eq!((reference(b"3 0 R"), reference(b"4\n0\tR")), (Some((3, 0)), Some((4, 0))));
        for not in [&b"3"[..], b"null", b"/R", b"(3 0 R)", b"-1 0 R", b"1 2 3 R"] {
            assert_eq!(reference(not), None);
        }
    }
}
