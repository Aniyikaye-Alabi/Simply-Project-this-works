//! The status badge on each row of the show list (PRD SL-3, SL-5).

use crate::cue_stack::CueStack;
use crate::item::Item;
use crate::resolver::{next_in_line, resolve, Controls, Program};

/// The badge shown on a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    /// No badge.
    None,
    /// The green "ON SCREEN" badge: this row is what the audience sees (SL-5).
    OnScreen,
    /// "Next in line": the first eye-on, ready row beneath the one on screen (SL-5).
    NextInLine,
    /// The warning badge: the eye is on but the item cannot be shown, so it is
    /// skipped (PRD section 4).
    NotAvailable,
}

/// One badge per row, in the same order as [`CueStack::items`].
///
/// Badges describe the list itself and ignore blackout and freeze. During a blackout
/// the UI shows its own red banner, and the rows keep showing what will come back.
#[must_use]
pub fn badges(stack: &CueStack) -> Vec<Badge> {
    let on_screen: Option<&Item> = match resolve::<()>(stack, Controls::default(), None) {
        Program::Item(item) => Some(item),
        _ => None,
    };
    let next = on_screen.and_then(|current| next_in_line(stack, current));

    stack
        .items()
        .iter()
        .map(|item| {
            if on_screen.is_some_and(|current| current.id == item.id) {
                Badge::OnScreen
            } else if next.is_some_and(|n| n.id == item.id) {
                Badge::NextInLine
            } else if item.is_flagged() {
                Badge::NotAvailable
            } else {
                Badge::None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{ItemId, ItemState};

    fn item(id: u64, visible: bool, state: ItemState) -> Item {
        Item {
            id: ItemId(id),
            name: format!("item {id}"),
            visible,
            state,
        }
    }

    fn stack(items: Vec<Item>) -> CueStack {
        items.into_iter().collect()
    }

    #[test]
    fn sl_5_top_eligible_row_is_on_screen_and_the_next_one_is_next_in_line() {
        let s = stack(vec![
            item(1, true, ItemState::Ready),
            item(2, true, ItemState::Ready),
            item(3, true, ItemState::Ready),
        ]);
        assert_eq!(
            badges(&s),
            vec![Badge::OnScreen, Badge::NextInLine, Badge::None]
        );
    }

    #[test]
    fn sl_3_eye_on_but_missing_is_flagged_and_skipped() {
        let s = stack(vec![
            item(1, true, ItemState::Missing),
            item(2, true, ItemState::Ready),
        ]);
        assert_eq!(badges(&s), vec![Badge::NotAvailable, Badge::OnScreen]);
    }

    #[test]
    fn sl_3_hidden_rows_have_no_badge_even_when_missing() {
        let s = stack(vec![
            item(1, false, ItemState::Missing),
            item(2, false, ItemState::Ready),
        ]);
        assert_eq!(badges(&s), vec![Badge::None, Badge::None]);
    }

    #[test]
    fn sl_5_nothing_on_screen_means_no_on_screen_or_next_badge() {
        let s = stack(vec![
            item(1, true, ItemState::Loading),
            item(2, false, ItemState::Ready),
        ]);
        assert_eq!(badges(&s), vec![Badge::NotAvailable, Badge::None]);
        assert!(badges(&CueStack::new()).is_empty());
    }

    #[test]
    fn sl_5_one_eligible_row_has_no_next_in_line() {
        let s = stack(vec![
            item(1, true, ItemState::Ready),
            item(2, false, ItemState::Ready),
        ]);
        assert_eq!(badges(&s), vec![Badge::OnScreen, Badge::None]);
    }

    #[test]
    fn sl_4_reorder_moves_the_on_screen_badge() {
        let mut s = stack(vec![
            item(1, true, ItemState::Ready),
            item(2, true, ItemState::Ready),
        ]);
        assert!(s.move_item(1, 0));
        assert_eq!(badges(&s), vec![Badge::OnScreen, Badge::NextInLine]);
        assert_eq!(s.items().first().map(|i| i.id), Some(ItemId(2)));
    }
}
