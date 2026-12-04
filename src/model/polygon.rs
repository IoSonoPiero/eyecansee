//! The triangles of a polygon or of a fan and of a strip, as positions among their corners (0 to
//! `n` − 1), shared by the readers of the formats that have them (audit 17/11, 6.22: the same
//! sums were written in five files). Each reader maps the positions to its own corners.
// ponytail: a fan is right for convex polygons; concave ones may cover their notches

/// The fan over `n` corners: the first with each two next ones.
pub(crate) fn fan(n: usize) -> impl Iterator<Item = [usize; 3]> {
    (1..n.saturating_sub(1)).map(|k| [0, k, k + 1])
}

/// The strip over `n` corners: each three next ones, every other triangle turned the other way so
/// that all face the same side.
pub(crate) fn strip(n: usize) -> impl Iterator<Item = [usize; 3]> {
    (0..n.saturating_sub(2)).map(|k| if k % 2 == 0 { [k, k + 1, k + 2] } else { [k + 1, k, k + 2] })
}

#[cfg(test)]
mod tests {
    use super::{fan, strip};

    #[test]
    fn fans_and_strips_as_before() {
        assert_eq!(fan(5).collect::<Vec<_>>(), [[0, 1, 2], [0, 2, 3], [0, 3, 4]]);
        assert_eq!(strip(5).collect::<Vec<_>>(), [[0, 1, 2], [2, 1, 3], [2, 3, 4]]);
        for n in 0..3 {
            assert_eq!((fan(n).count(), strip(n).count()), (0, 0));
        }
    }
}
