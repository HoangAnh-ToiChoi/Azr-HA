//! Which icons already on the Dock can stay when the list changes, so opening
//! one app does not build every other icon again.

/// For each new entry, the old one (by index) that can take its place. An old
/// entry is handed out once.
pub fn kept<K: PartialEq>(old: &[K], new: &[K]) -> Vec<Option<usize>> {
    let mut free = vec![true; old.len()];
    new.iter()
        .map(|want| {
            let i = (0..old.len()).find(|&i| free[i] && old[i] == *want)?;
            free[i] = false;
            Some(i)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_one_app_builds_only_its_own_icon() {
        let old = [("chrome", true), ("steam", false), ("bin", false)];
        let new = [
            ("chrome", true),
            ("steam", false),
            ("word", true),
            ("bin", false),
        ];
        assert_eq!(kept(&old, &new), [Some(0), Some(1), None, Some(2)]);
    }

    #[test]
    fn an_app_that_starts_running_gets_a_new_icon_with_its_dot() {
        let old = [("chrome", false), ("steam", false)];
        let new = [("chrome", true), ("steam", false)];
        assert_eq!(kept(&old, &new), [None, Some(1)]);
    }

    #[test]
    fn a_closed_app_leaves_and_the_others_stay_in_their_new_order() {
        assert_eq!(kept(&["a", "b", "c"], &["c", "a"]), [Some(2), Some(0)]);
        assert_eq!(kept::<&str>(&[], &["a"]), [None]);
        assert!(kept::<&str>(&["a"], &[]).is_empty());
    }

    #[test]
    fn two_separators_never_share_one_line() {
        assert_eq!(
            kept(&["", "a", ""], &["", "", ""]),
            [Some(0), Some(2), None]
        );
    }
}
