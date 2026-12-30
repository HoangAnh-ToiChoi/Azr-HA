//! Pictures kept by name. When there are too many, the ones the last draw did
//! not use go; what is on screen now is never made again for nothing.

use std::collections::HashMap;

pub struct RecentCache<V> {
    entries: HashMap<String, (V, u64)>,
    round: u64,
}

impl<V> Default for RecentCache<V> {
    fn default() -> Self {
        RecentCache {
            entries: HashMap::new(),
            round: 0,
        }
    }
}

impl<V> RecentCache<V> {
    /// A new draw begins; with more than `limit` entries, those the draw
    /// before did not use are dropped.
    pub fn next_round(&mut self, limit: usize) {
        if self.entries.len() > limit {
            let last = self.round;
            self.entries.retain(|_, (_, used)| *used >= last);
        }
        self.round += 1;
    }

    pub fn get(&mut self, key: &str) -> Option<&V> {
        let round = self.round;
        self.entries.get_mut(key).map(|(value, used)| {
            *used = round;
            &*value
        })
    }

    pub fn insert(&mut self, key: String, value: V) {
        self.entries.insert(key, (value, self.round));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_hour_of_clock_texts_never_costs_the_menu_titles() {
        let mut cache = RecentCache::default();
        let mut made = 0;
        for minute in 0..200 {
            cache.next_round(120);
            for title in ["File", "Edit"] {
                if cache.get(title).is_none() {
                    made += 1;
                    cache.insert(title.to_string(), 0);
                }
            }
            cache.insert(format!("clock {minute}"), minute);
        }
        assert_eq!(made, 2);
        assert!(cache.entries.len() <= 122);
    }

    #[test]
    fn few_pictures_are_all_kept() {
        let mut cache = RecentCache::default();
        cache.insert("Zed".into(), 1);
        for _ in 0..50 {
            cache.next_round(120);
        }
        assert_eq!(cache.get("Zed"), Some(&1));
        assert_eq!(cache.get("Chrome"), None);
    }
}
