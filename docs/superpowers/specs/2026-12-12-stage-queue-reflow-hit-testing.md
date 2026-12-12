# Stage right queue: keep cards and clicks aligned while reflowing

## Problem

When a window is minimized into the right Stage queue, the new card enters the vertical stack and existing cards move to their new rows. Near the bottom of the queue, a moving card can cover or be mistaken for the card the user clicked. The user reports that the stack appears to move downward and interfere with the selected app.

## Findings from the current code

- `crates/core/src/stage.rs::queue_front` inserts new groups at the front, so older groups move down.
- `crates/app/src/stage.rs::St::rebuild` computes final vertical rows and animates existing containers from their previous Y coordinate to the new row.
- The same function stores `Slot::rect` at the final row immediately.
- `strip_proc` uses `Slot::rect` for both hover and click hit-testing while the visual containers may still be between their old and new rows. The visible card and its clickable row can therefore disagree during reflow.
- When all rows do not fit, `rebuild` scales the whole stack to the available height. The title tail is added after that fit calculation, so the last row needs an explicit bounds check too.

## Desired behavior

- A minimized window still flies into the right queue; newest items remain at the top and older items move down.
- Cards never cover the app the user is working in outside the queue bounds.
- Hovering or clicking a card always resolves to the card visibly under the pointer, including the last row and while neighboring cards move.
- The bottom card and its title remain inside the usable screen area. If the configured queue cannot fit at a usable size, the layout must keep a reliable way to reach every card instead of shrinking hit areas into each other.
- Existing minimize routing, queue order, window restore behavior, game handling, and live-preview preference stay unchanged.

## Proposed implementation

1. Keep each row paired with its app identity. While rows reflow, disable hover and ignore clicks; do not replay a saved pointer coordinate after the rows have moved. Once settled, a click activates only the app in the row under the pointer.
2. Keep the queue's current newest-first ordering. Animate the new card into the top row and the existing rows downward without changing their identities or overlapping their hit targets.
3. Calculate available height including the title tail and bottom padding. Reduce spacing before card size. Enforce non-overlapping row hit areas; if the queue still cannot fit, use a bounded visible stack with a way to reach the remaining rows rather than allowing the last row to spill over the desktop.
4. Keep all changes in Stage layout and hit-testing. Do not change game/fullscreen logic, app activation policy, or unrelated Dock behavior.

## Acceptance checks

- Minimize several apps one by one: the newest card enters at the top and earlier cards move down without covering the desktop work area.
- During the shift, move and click over cards at the top, middle, and bottom. No app activates and no click is replayed when the animation ends. After the shift, click each location and confirm it brings forward the app visibly under the pointer.
- Click a card to restore it. Its card disappears from the queue immediately, remaining cards reflow, and further queue clicks are ignored until the selected app finishes its flight and foreground handoff.
- Repeat with the maximum queue count, titles on and off, right and left queue positions, and a display where the queue reaches its height limit. The bottom card remains visible and clickable.
- Restore an app from the bottom row, then minimize it again. The row order and click target remain correct.
- Confirm a fullscreen game and normal windows keep their existing behavior.

## Files expected to change

- `crates/app/src/stage.rs`: queue row layout, reflow state, hover/click hit-testing.
- `crates/core/src/stage.rs` only if a pure layout/overflow rule needs to be extracted for reuse; otherwise leave it unchanged.
