//! Size limits for in-memory caches (pure). Owned by task L.

use std::collections::HashSet;
use std::hash::Hash;

/// Keys present in `have` that are not in `wanted`: these cache entries can be dropped.
pub fn stale_keys<K: Eq + Hash>(have: impl IntoIterator<Item = K>, wanted: &HashSet<K>) -> Vec<K> {
    have.into_iter().filter(|k| !wanted.contains(k)).collect()
}

/// Given keys ordered oldest first, the ones to drop so at most `cap` remain.
pub fn evict_oldest<K: Clone>(oldest_first: &[K], cap: usize) -> Vec<K> {
    let extra = oldest_first.len().saturating_sub(cap);
    oldest_first[..extra].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(v: &[&str]) -> HashSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn closed_apps_lose_their_screenshot() {
        let have = ["chrome", "discord", "code"].map(String::from);
        let mut gone = stale_keys(have, &set(&["chrome", "code"]));
        gone.sort();
        assert_eq!(gone, vec!["discord".to_string()]);
    }

    #[test]
    fn apps_still_in_stage_keep_their_screenshot() {
        let have = ["a", "b"].map(String::from);
        assert!(stale_keys(have, &set(&["a", "b", "c"])).is_empty());
    }

    #[test]
    fn nothing_wanted_clears_everything() {
        let have = ["a", "b"].map(String::from);
        assert_eq!(stale_keys(have, &HashSet::new()).len(), 2);
    }

    #[test]
    fn screenshot_cache_never_exceeds_its_cap() {
        let order: Vec<u32> = (0..10).collect();
        assert_eq!(order.len() - evict_oldest(&order, 4).len(), 4);
        assert_eq!(evict_oldest(&order, 0).len(), 10);
    }

    #[test]
    fn most_recent_entries_are_kept() {
        let order = vec![1, 2, 3, 4, 5];
        assert_eq!(evict_oldest(&order, 2), vec![1, 2, 3]);
    }

    #[test]
    fn under_cap_evicts_nothing() {
        assert!(evict_oldest(&[1, 2], 5).is_empty());
        assert!(evict_oldest::<u8>(&[], 0).is_empty());
    }
}
