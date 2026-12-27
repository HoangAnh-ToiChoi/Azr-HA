//! What Azr's calendar and notification panel shows, without any drawing:
//! notifications stacked by app, the month on screen and the picked day.

use crate::island::calendar::{days_in_month, month_short, shift_month};
use std::collections::HashSet;

/// Older notifications than these stay in Windows' own panel.
pub const MOST: usize = 30;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: u32,
    pub app_id: String,
    pub app: String,
    pub title: String,
    pub body: String,
    /// 100 ns since 1601, like Windows gives it.
    pub created: i64,
}

impl Toast {
    /// What stacks with it.
    pub fn stack(&self) -> &str {
        if self.app_id.is_empty() {
            &self.app
        } else {
            &self.app_id
        }
    }
}

/// One card. `more` counts the older ones hidden behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card<'a> {
    pub toast: &'a Toast,
    pub more: usize,
}

/// One card per app, the app with the newest notification first; an app in
/// `open` shows all of its own, newest first.
pub fn cards<'a>(toasts: &'a [Toast], open: &HashSet<String>) -> Vec<Card<'a>> {
    let mut all: Vec<&Toast> = toasts.iter().collect();
    all.sort_by_key(|t| std::cmp::Reverse((t.created, t.id)));
    all.truncate(MOST);
    let mut out = Vec::new();
    let mut done = HashSet::new();
    for first in &all {
        if !done.insert(first.stack()) {
            continue;
        }
        let stack = all.iter().filter(|t| t.stack() == first.stack());
        if open.contains(first.stack()) {
            out.extend(stack.map(|toast| Card { toast, more: 0 }));
        } else {
            out.push(Card {
                toast: first,
                more: stack.count() - 1,
            });
        }
    }
    out
}

/// How many cards there are while every stack is closed.
pub fn stacks(toasts: &[Toast]) -> usize {
    cards(toasts, &HashSet::new()).len()
}

/// The X of a card: on a closed stack it takes away everything of that app,
/// otherwise the next one would just take its place and nothing seem to happen.
pub fn taken_by_x(toasts: &[Toast], card: Card) -> Vec<u32> {
    toasts
        .iter()
        .filter(|t| t.id == card.toast.id || (card.more > 0 && t.stack() == card.toast.stack()))
        .map(|t| t.id)
        .collect()
}

/// The first card on screen after scrolling by `by`, when `fit` cards fit.
pub fn scroll(first: usize, by: i32, cards: usize, fit: usize) -> usize {
    let last = cards.saturating_sub(fit) as i64;
    (first as i64 + by as i64).clamp(0, last) as usize
}

/// "now", "5 min", "3 h", "2 d".
pub fn age(created: i64, now: i64, en: bool) -> String {
    let minutes = (now - created).max(0) / 600_000_000;
    let (n, unit) = match minutes {
        0 => return if en { "now" } else { "vừa xong" }.into(),
        1..=59 => (minutes, if en { "min" } else { "phút" }),
        60..=1439 => (minutes / 60, if en { "h" } else { "giờ" }),
        _ => (minutes / 1440, if en { "d" } else { "ngày" }),
    };
    format!("{n} {unit}")
}

/// The picked day; its month is the one on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Day {
    /// The same day some months away, or that month's last one.
    pub fn months_away(self, by: i32) -> Self {
        let (year, month) = shift_month(self.year, self.month, by);
        Self {
            year,
            month,
            day: self.day.min(days_in_month(year, month)),
        }
    }

    pub fn title(self, en: bool) -> String {
        if en {
            format!("{} {}", month_short(self.month, true), self.year)
        } else {
            format!("Tháng {}, {}", self.month, self.year)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(id: u32, app: &str, minute: i64) -> Toast {
        Toast {
            id,
            app_id: format!("com.{app}"),
            app: app.into(),
            title: String::new(),
            body: String::new(),
            created: minute * 600_000_000,
        }
    }

    fn ids(cards: &[Card]) -> Vec<(u32, usize)> {
        cards.iter().map(|c| (c.toast.id, c.more)).collect()
    }

    #[test]
    fn notifications_group_by_app_newest_first() {
        let list = [
            toast(1, "zalo", 1),
            toast(2, "mail", 5),
            toast(3, "zalo", 9),
        ];
        assert_eq!(ids(&cards(&list, &HashSet::new())), [(3, 1), (2, 0)]);
        let open = HashSet::from(["com.zalo".to_string()]);
        assert_eq!(ids(&cards(&list, &open)), [(3, 0), (1, 0), (2, 0)]);
    }

    #[test]
    fn removing_the_last_notification_of_an_app_removes_its_group() {
        let mut list = vec![toast(1, "zalo", 1), toast(2, "mail", 5)];
        list.retain(|t| t.id != 1);
        assert_eq!(ids(&cards(&list, &HashSet::new())), [(2, 0)]);
        assert!(cards(&[], &HashSet::new()).is_empty());
    }

    #[test]
    fn the_x_of_a_closed_stack_clears_the_whole_app() {
        let list = [
            toast(1, "zalo", 1),
            toast(2, "mail", 5),
            toast(3, "zalo", 9),
        ];
        let closed = cards(&list, &HashSet::new());
        assert_eq!(taken_by_x(&list, closed[0]), [1, 3]);
        assert_eq!(taken_by_x(&list, closed[1]), [2]);
        assert_eq!(stacks(&list), 2);
        let open = HashSet::from(["com.zalo".to_string()]);
        assert_eq!(
            taken_by_x(&list, cards(&list, &open)[0]),
            [3],
            "opened: one"
        );
    }

    #[test]
    fn a_flood_of_notifications_is_cut_to_the_newest() {
        let list: Vec<_> = (0..200).map(|i| toast(i, "zalo", i as i64)).collect();
        let open = HashSet::from(["com.zalo".to_string()]);
        let shown = cards(&list, &open);
        assert_eq!((shown.len(), shown[0].toast.id), (MOST, 199));
    }

    #[test]
    fn scrolling_stops_at_both_ends() {
        assert_eq!(scroll(0, -1, 9, 4), 0);
        assert_eq!(scroll(4, 3, 9, 4), 5);
        assert_eq!(scroll(3, 0, 2, 4), 0, "cards were removed");
    }

    #[test]
    fn next_month_from_december_goes_to_january_next_year() {
        let d = Day {
            year: 2026,
            month: 12,
            day: 27,
        }
        .months_away(1);
        assert_eq!((d.year, d.month, d.day), (2027, 1, 27));
        assert_eq!(d.title(false), "Tháng 1, 2027");
        assert_eq!(d.title(true), "Jan 2027");
    }

    #[test]
    fn selected_day_stays_valid_in_a_shorter_month() {
        let d = Day {
            year: 2027,
            month: 1,
            day: 31,
        }
        .months_away(1);
        assert_eq!((d.month, d.day), (2, 28));
    }

    #[test]
    fn a_message_says_how_long_ago_it_came() {
        let at = |m: i64| m * 600_000_000;
        assert_eq!(age(at(10), at(10), false), "vừa xong");
        assert_eq!(age(at(10), at(15), false), "5 phút");
        assert_eq!(age(at(0), at(185), true), "3 h");
        assert_eq!(age(at(0), at(2 * 1440), false), "2 ngày");
        assert_eq!(age(at(20), at(10), true), "now", "clock set back");
    }
}
