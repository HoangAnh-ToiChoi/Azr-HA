//! The song every surface shows. The island hears it from Windows and writes it
//! here; Control Center reads it, so the two can never disagree.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub has_media: bool,
    pub playing: bool,
}

/// What came with an update about the cover.
pub enum Cover<A> {
    Same,
    None,
    New(A),
}

#[derive(Clone, Debug)]
pub struct NowPlaying<A> {
    pub track: Track,
    pub cover: Option<A>,
}

impl<A> Default for NowPlaying<A> {
    fn default() -> Self {
        Self {
            track: Track::default(),
            cover: None,
        }
    }
}

impl<A> NowPlaying<A> {
    /// Takes the update in; true when there is something new to draw.
    pub fn update(&mut self, track: Track, cover: Cover<A>) -> bool {
        let mut changed = self.track != track;
        self.track = track;
        match cover {
            Cover::Same => {}
            Cover::None => changed |= self.cover.take().is_some(),
            Cover::New(c) => {
                self.cover = Some(c);
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, playing: bool) -> Track {
        Track {
            title: title.into(),
            artist: "Artist".into(),
            has_media: true,
            playing,
        }
    }

    #[test]
    fn opening_control_center_mid_song_finds_the_song_and_its_cover() {
        let mut now = NowPlaying::default();
        assert!(now.update(song("One", true), Cover::New(7)));
        // Nothing new arrives after this: the panel opens later and reads it.
        assert_eq!(now.track.title, "One");
        assert!(now.track.has_media && now.track.playing);
        assert_eq!(now.cover, Some(7));
    }

    #[test]
    fn a_moving_song_position_does_not_redraw_the_tile() {
        let mut now = NowPlaying::default();
        now.update(song("One", true), Cover::New(7));
        assert!(!now.update(song("One", true), Cover::Same));
        assert_eq!(now.cover, Some(7));
    }

    #[test]
    fn pausing_redraws_the_tile_and_keeps_the_cover() {
        let mut now = NowPlaying::default();
        now.update(song("One", true), Cover::New(7));
        assert!(now.update(song("One", false), Cover::Same));
        assert!(!now.track.playing);
        assert_eq!(now.cover, Some(7));
    }

    #[test]
    fn a_cover_that_arrives_late_is_drawn() {
        let mut now = NowPlaying::default();
        now.update(song("One", true), Cover::None);
        assert!(now.update(song("One", true), Cover::New(7)));
        assert_eq!(now.cover, Some(7));
    }

    #[test]
    fn a_song_without_a_cover_does_not_keep_the_previous_one() {
        let mut now = NowPlaying::default();
        now.update(song("One", true), Cover::New(7));
        assert!(now.update(song("Two", true), Cover::None));
        assert_eq!(now.cover, None);
    }

    #[test]
    fn closing_the_player_clears_the_tile() {
        let mut now = NowPlaying::default();
        now.update(song("One", true), Cover::New(7));
        assert!(now.update(Track::default(), Cover::None));
        assert!(!now.track.has_media && now.cover.is_none());
    }
}
