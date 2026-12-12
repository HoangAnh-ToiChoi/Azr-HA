# Slider feedback and Azr notifications

## Findings

- Sound and brightness controls are custom Composition sliders in Control Center; app volume is also available in the Sound popup.
- Control Center redraws slider positions from asynchronous audio/brightness state. A delayed system update must not overwrite the position while a drag is active.
- Sound popup updates the slider geometry during dragging, then redraws percentage text on release. Brightness changes can fail on unsupported hardware and currently log failure rather than presenting direct feedback.
- Azr update notices use `Shell_NotifyIconW(NIF_INFO)`. Windows Shell controls the location and visual style of these notices. Azr cannot safely reposition all Windows or third-party notifications.

## Desired behavior

### Sliders

- During drag, thumb and fill track the pointer smoothly, without delayed state updates pulling them backward.
- Apply immediate drag feedback consistently in Control Center, the Sound popup, and the compact volume/brightness HUD; update the visible percentage during the drag.
- The displayed percentage agrees with the requested level during and after dragging.
- Hardware/session state updates from other controls catch up after release without overriding an active drag.
- Unsupported or failed brightness changes are clearly communicated; do not present an unconfirmed value as if the hardware accepted it.
- Keep device volume, per-app volume, and brightness behavior separate. Keep slow system calls off the UI thread.

### Notifications

- Show Azr-owned update notices at the upper-right using the shared popup theme and a smooth enter/exit animation.
- Replace only Azr's update notice path. Leave Windows and other applications' notifications under Windows Shell control.
- Add an in-app switch for Azr-owned update notices and suppress/hide them while a game owns the screen. Native Windows and third-party notifications remain unchanged because Windows Shell controls their UI and placement.

## Implementation constraints

- Keep slider changes in `controlcenter.rs`, `soundmenu.rs`, `hud.rs`, and only directly required audio/brightness service modules.
- Implement the Azr notice in an isolated Azr-owned popup module or existing popup host, with its opt-in switch in Settings. Do not intercept Windows notifications or change global notification settings.
- Do not refactor Stage, Dock, or shared theme tokens as part of slider feedback. Reuse existing theme values and motion curves.

## Acceptance checks

- Drag device volume, app volume, and brightness; the thumb and fill follow continuously and percentages stay in sync.
- Change system volume or brightness from another control while the panel is open; it updates after the drag ends without fighting the pointer.
- Exercise unsupported or failed brightness changes and confirm the UI reports failure.
- Trigger an Azr update notice and confirm it appears at the upper-right with the shared theme and smooth motion.
- Turn Azr update notices off and on in Settings. Confirm an active notice closes when a game takes the screen, and no update notice appears while that game is active.
- Confirm Windows and third-party notifications retain their Windows-managed position and appearance.
