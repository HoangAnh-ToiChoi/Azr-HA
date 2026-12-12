# Stage flight lifecycle and motion

## Problem

Stage's full-screen composition window can outlive the animation or target window during minimize, restore, close, and foreground handoff. The user reports duplicate-looking movement, a brief hitch when a window enters the desktop, repeated movement in battery saver mode, and a black surface left on the desktop after the last app disappears.

## Findings from the current code

- WinEvent hooks post minimize events to `stage_minimize::queue_minimize`; `MIN_SETTLE_MS`, `minimize_is_echo`, and `minimizes_to_park` already coalesce some duplicate and burst events.
- `St::apply` calls `finish_fly` before starting another flight. `finish_fly` moves the popup into `dying`; cleanup is controlled by `T_FLYEND` and `WM_FRONT` handoff.
- The restore path can keep the final flight surface visible while waiting for the foreground handoff. A fallback timer handles a missing `WM_FRONT`, but its deadline is subject to Windows timer scheduling, especially under battery saver.
- Live preview setup and capture also schedule work on the Stage controller. They must stay out of the critical flight/handoff window.
- `start_fly` creates or reuses a screen-sized popup and surfaces. All exit paths need a clear hide/cleanup rule, including target destruction and fullscreen interruption.

## Desired behavior

- One minimize action creates at most one Stage card and one flight, even when Windows emits overlapping minimize, hide, or destroy events.
- Closing an app cancels or finishes any flight owned by that HWND. No duplicate card or stale flight surface remains.
- The flight popup is hidden and cleared after completion, failed activation, target close, fullscreen interruption, or Stage shutdown. The desktop is clear when no app is foregrounded.
- Minimize-to-queue and queue-to-desktop motion stay smooth during rapid app lifecycle events and battery saver mode.
- Once a queue card is selected, remove that card from the queue immediately; ignore more queue clicks until the flight and foreground handoff finish.
- Preserve game/fullscreen routing, activation policy, queue order, and live-preview preference.

## Implementation constraints

- Keep changes in Stage minimize bookkeeping, flight lifecycle, and flight animation. Do not refactor Dock, window switching, audio, or global popup theme code.
- Deduplicate by HWND and lifecycle state; do not suppress a genuine later minimize after the app is restored.
- Treat animation completion and HWND handoff as separate events. Every path must eventually hide the overlay even if Windows delays or omits a foreground event.
- Keep expensive GPU/capture setup off the UI thread while a flight is active.
- Create the one-time live-preview GPU device on a worker. Attach it to the Composition device on the UI thread only after the device is ready.

## Acceptance checks

- Minimize, restore, and close the same app repeatedly, including rapid sequences and battery saver mode. Each minimize creates one queue card and one flight.
- Close the target during flight and verify no card duplication or black/ghost surface remains.
- Restore a queued app repeatedly and verify it lands in the foreground without a visible hitch or a stale overlay.
- Verify the desktop is clear after closing the last foreground app and after Stage is deactivated.
- Confirm fullscreen games keep their existing routing and activation behavior.

## Files expected to change

- `crates/app/src/stage.rs`
- `crates/app/src/stage_minimize.rs`
- `crates/app/src/stage_winops.rs`
- `crates/ui/src/gfx.rs`
- `crates/core/src/stage.rs` only if a pure deduplication rule needs to be tested independently.
