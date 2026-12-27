//! Text rules for the Dock's live effects (Windows evaluates them itself).

/// Icons an effect reads: `n3` in the text is icon 3. Handing every effect
/// every icon froze Azr for ~30 ms each time the Dock changed.
pub fn icons_used(text: &str) -> Vec<usize> {
    let mut used: Vec<usize> = text
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
        .filter_map(|word| word.strip_prefix('n')?.split_once('.')?.0.parse().ok())
        .collect();
    used.sort_unstable();
    used.dedup();
    used
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_effect_is_given_only_the_icons_it_reads() {
        assert_eq!(
            icons_used("(10.000 + 48.000*n0.Scale.X + 48.000*n12.Scale.X)/2"),
            [0, 12]
        );
        assert_eq!(icons_used("n2.Offset.X + n2.Scale.X"), [2]);
    }

    #[test]
    fn an_effect_following_only_the_pointer_needs_no_icon() {
        assert!(icons_used("1 + 0.5*p.k*(1 + Cos(3.14*Clamp(Abs(p.cx - 3.0), 0, 1)))").is_empty());
        assert!(icons_used("").is_empty());
    }

    #[test]
    fn names_that_only_look_like_icons_are_ignored() {
        assert!(icons_used("Min(1, 2) + pn1.X + n.X + n3 + n4x.Y").is_empty());
    }
}
