//! A name read as a pattern, as ProFTPD reads the last name of the path of LIST (16/12, FTL):
//! `*` any letters, `?` one, `[…]` one of those in the brackets (`a-z` a range, `!` or `^` first:
//! none of them). Only for the fake server (`super::Seen::list_answer`).

/// Whether `name` holds a letter of a pattern.
pub(super) fn pattern(name: &str) -> bool {
    name.contains(['*', '?', '['])
}

/// Whether the pattern `pat` finds the name `name`.
pub(super) fn finds(pat: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pat.chars().collect(), name.chars().collect());
    at(&p, &n)
}

fn at(p: &[char], n: &[char]) -> bool {
    match p.first() {
        None => n.is_empty(),
        Some('*') => (0..=n.len()).any(|i| at(&p[1..], &n[i..])),
        Some('?') => !n.is_empty() && at(&p[1..], &n[1..]),
        Some('[') => match (class(&p[1..], n.first()), p.iter().position(|c| *c == ']')) {
            (Some(true), Some(end)) => at(&p[end + 1..], &n[1..]),
            (Some(false), Some(_)) => false,
            // No "]": a "[" as itself.
            _ => n.first() == Some(&'[') && at(&p[1..], &n[1..]),
        },
        Some(c) => n.first() == Some(c) && at(&p[1..], &n[1..]),
    }
}

/// Whether the letter `c` is in the class that starts at `p` (after its "["); `None`: no class.
fn class(p: &[char], c: Option<&char>) -> Option<bool> {
    let end = p.iter().position(|c| *c == ']')?;
    let c = *c?;
    let (not, set) = match p[..end].first() {
        Some('!' | '^') => (true, &p[1..end]),
        _ => (false, &p[..end]),
    };
    let mut found = false;
    let mut i = 0;
    while i < set.len() {
        if i + 2 < set.len() && set[i + 1] == '-' {
            found |= (set[i]..=set[i + 2]).contains(&c);
            i += 3;
        } else {
            found |= set[i] == c;
            i += 1;
        }
    }
    Some(found != not)
}

#[cfg(test)]
mod tests {
    /// The names of the captures of 16/12 (FTL).
    #[test]
    fn names_of_the_captures() {
        use super::finds;
        assert!(finds("Foto [2024]", "Foto 0") && finds("Foto [2024]", "Foto 2") && finds("Foto [2024]", "Foto 4"));
        assert!(!finds("Foto [2024]", "Foto [2024]") && !finds("Foto [2024]", "Foto 1"));
        assert!(finds("a*b", "axxb") && finds("a*b", "a*b") && finds("a*b", "ab") && !finds("a*b", "abc"));
        assert!(!finds("Solo [7]", "Solo [7]") && finds("Solo [7]", "Solo 7"));
        assert!(finds("[!a]x", "bx") && !finds("[!a]x", "ax") && finds("[a-c]?", "bz"));
    }
}
