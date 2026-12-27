//! Which picture of a program the Dock can take from the program's own file.

/// The file stores its icon in the full 256 size and in no other (Delta
/// Force). `group` is the file's icon list (RT_GROUP_ICON). Windows keeps its
/// own copies of icons and for such a file now and then hands out a tiny one in
/// a frame, which then stayed on the Dock: these are read from the file.
pub fn only_full_size(group: &[u8]) -> bool {
    const HEAD: usize = 6;
    const ENTRY: usize = 14;
    let Some(count) = group.get(4..HEAD) else {
        return false;
    };
    let count = u16::from_le_bytes([count[0], count[1]]) as usize;
    let Some(entries) = group.get(HEAD..HEAD + count * ENTRY) else {
        return false;
    };
    // The width is one byte: 256 does not fit and is written as 0.
    count > 0 && entries.chunks_exact(ENTRY).all(|e| e[0] == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An icon list with these widths; 256 is written as 0, as in real files.
    fn group(widths: &[u32]) -> Vec<u8> {
        let mut v = vec![0, 0, 1, 0, widths.len() as u8, 0];
        for w in widths {
            let side = (w % 256) as u8;
            v.extend([side, side, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0, 1, 0]);
        }
        v
    }

    #[test]
    fn delta_force_icon_is_read_from_the_game_file_itself() {
        assert!(only_full_size(&group(&[256])));
    }

    #[test]
    fn docker_zalo_and_the_garena_launcher_keep_the_usual_icon() {
        assert!(!only_full_size(&group(&[256, 128, 48, 32, 24, 16])));
        assert!(!only_full_size(&group(&[48, 32, 16])), "no big one at all");
    }

    #[test]
    fn a_broken_or_empty_icon_list_is_left_to_windows() {
        assert!(!only_full_size(&[]));
        assert!(!only_full_size(&group(&[])));
        assert!(!only_full_size(&group(&[256])[..10]), "cut short");
        assert!(
            !only_full_size(&[0, 0, 1, 0, 255, 255, 0, 0]),
            "false count"
        );
    }
}
