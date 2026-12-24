//! The few pieces of PDF's syntax the engine writes with (engine 1.3, the layers): a dictionary
//! as it is written, split into its keys and the bytes of their values, and written again with
//! some keys left out or added; the values are copied byte for byte, so that what is not changed
//! stays as the file had it.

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

/// The entries of the dictionary written in `raw` (from `<<` to `>>`, white space around): each
/// key as written, without its slash, and its value's bytes. None when it is not one.
pub(crate) fn entries(raw: &[u8]) -> Option<Vec<(&[u8], &[u8])>> {
    let mut i = skip_white(raw, 0);
    if raw.get(i..i + 2)? != b"<<" {
        return None;
    }
    i += 2;
    let mut out = Vec::new();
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
        out.push((&raw[i + 1..key_end], &raw[at..end]));
        i = end;
    }
}

/// The value of `key` in the dictionary `raw`.
pub(crate) fn get<'a>(raw: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    entries(raw)?.into_iter().find(|(k, _)| *k == key).map(|(_, v)| v)
}

/// The dictionary `raw` written again: without the keys `drop`, then the entries `add` (key
/// without its slash, value as written).
pub(crate) fn rewrite(raw: &[u8], drop: &[&[u8]], add: &[(&[u8], &[u8])]) -> Option<Vec<u8>> {
    let mut out = b"<<".to_vec();
    let kept = entries(raw)?.into_iter().filter(|(k, _)| !drop.contains(k) && !add.iter().any(|(a, _)| a == k));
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
