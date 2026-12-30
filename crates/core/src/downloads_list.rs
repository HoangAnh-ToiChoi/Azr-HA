//! What the Downloads stack of the Dock shows.

/// Rows shown at once.
pub const SHOWN: usize = 5;

/// A file in the Downloads folder; times in milliseconds since 1970.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub modified: u64,
    /// When it appeared in the folder. A file from a zip or another disk keeps
    /// an old `modified`.
    pub created: u64,
}

impl Entry {
    fn arrived(&self) -> u64 {
        self.modified.max(self.created)
    }
}

/// The newest files that arrived after the list was last cleared.
pub fn newest(mut files: Vec<Entry>, cleared: u64) -> Vec<Entry> {
    files.retain(|f| f.arrived() > cleared);
    files.sort_by_key(|f| std::cmp::Reverse(f.arrived()));
    files.truncate(SHOWN);
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, modified: u64, created: u64) -> Entry {
        Entry {
            name: name.into(),
            path: name.into(),
            modified,
            created,
        }
    }

    fn names(files: Vec<Entry>) -> Vec<String> {
        files.into_iter().map(|f| f.name).collect()
    }

    #[test]
    fn the_stack_shows_the_five_newest_downloads() {
        let files = (1..=8).map(|i| file(&i.to_string(), i, i)).collect();
        assert_eq!(names(newest(files, 0)), ["8", "7", "6", "5", "4"]);
    }

    #[test]
    fn after_clearing_only_later_downloads_are_listed() {
        let files = vec![file("old", 10, 10), file("new", 30, 30)];
        assert_eq!(names(newest(files.clone(), 20)), ["new"]);
        assert!(newest(files, 40).is_empty());
    }

    #[test]
    fn a_file_with_an_old_date_downloaded_after_clearing_is_listed() {
        assert_eq!(names(newest(vec![file("zip", 5, 30)], 20)), ["zip"]);
    }
}
