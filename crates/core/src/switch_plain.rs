//! Alt+Tab while a game runs: one plain panel of icons in the middle of the
//! screen. No live pictures, desktops or blur, which the graphics card would
//! have to draw next to the game.

/// x, y, width, height.
pub type Area = (f32, f32, f32, f32);

const CARD: (f32, f32) = (132.0, 96.0);
const TITLE: f32 = 26.0;
const GAP: f32 = 16.0;
const PAD: f32 = 22.0;

/// Under each icon, from the bottom of its card.
pub fn title_area(card: Area, scale: f32) -> Area {
    (card.0, card.1 + card.3 + 4.0 * scale, card.2, 20.0 * scale)
}

/// The panel, a card per window, and the scale they are drawn at.
pub fn layout(count: usize, screen: (i32, i32), dpi: f32) -> (Area, Vec<Area>, f32) {
    let (w, h) = (screen.0.max(1) as f32, screen.1.max(1) as f32);
    let count = count.max(1);
    let size = |columns: usize, d: f32| {
        let rows = count.div_ceil(columns) as f32;
        let columns = columns as f32;
        (
            (columns * CARD.0 + (columns - 1.0) * GAP + 2.0 * PAD) * d,
            (rows * (CARD.1 + TITLE) + (rows - 1.0) * GAP + 2.0 * PAD) * d,
        )
    };
    // As few rows as fit at full size; too many windows make all of it smaller.
    let mut d = dpi;
    let columns = loop {
        let fits = |c: &usize| {
            let (pw, ph) = size(*c, d);
            pw <= w * 0.9 && ph <= h * 0.9
        };
        if let Some(columns) = (1..=count).rev().find(fits) {
            break columns;
        }
        d *= 0.9;
    };
    let (pw, ph) = size(columns, d);
    let panel = ((w - pw) / 2.0, (h - ph) / 2.0, pw, ph);
    let cards = (0..count)
        .map(|i| {
            let (row, column) = (i / columns, i % columns);
            let in_row = columns.min(count - row * columns) as f32;
            let row_w = (in_row * CARD.0 + (in_row - 1.0) * GAP) * d;
            (
                (w - row_w) / 2.0 + column as f32 * (CARD.0 + GAP) * d,
                panel.1 + (PAD + row as f32 * (CARD.1 + TITLE + GAP)) * d,
                CARD.0 * d,
                CARD.1 * d,
            )
        })
        .collect();
    (panel, cards, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_tab_next_to_a_game_is_one_row_in_the_middle_of_any_screen() {
        for (screen, dpi) in [
            ((2560, 1440), 1.75),
            ((1680, 1050), 1.75),
            ((1920, 1080), 1.0),
        ] {
            let (panel, cards, _) = layout(5, screen, dpi);
            assert!((panel.0 + panel.2 / 2.0 - screen.0 as f32 / 2.0).abs() < 0.1);
            assert!((panel.1 + panel.3 / 2.0 - screen.1 as f32 / 2.0).abs() < 0.1);
            assert!(cards.iter().all(|c| c.1 == cards[0].1), "{screen:?}");
        }
    }

    #[test]
    fn every_icon_and_its_name_lie_inside_the_panel() {
        for count in [0, 1, 7, 13, 40, 200] {
            for screen in [(600, 480), (1280, 720), (2560, 1440)] {
                let (p, cards, d) = layout(count, screen, 1.75);
                assert_eq!(cards.len(), count.max(1));
                assert!(p.0 >= 0.0 && p.1 >= 0.0);
                for c in cards {
                    let t = title_area(c, d);
                    assert!(c.0 >= p.0 && c.0 + c.2 <= p.0 + p.2 + 0.1);
                    assert!(c.1 >= p.1 && t.1 + t.3 <= p.1 + p.3 + 0.1);
                }
            }
        }
    }
}
