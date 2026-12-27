<div align="center">
<img src="./assets/brand/azr-liquid-glass.png" width="144" alt="Azr Logo">
<h1>Azr</h1>
<p>Desktop customization for Windows 11.</p>

[English](README.md) · [Tiếng Việt](README.vi.md)

[![Build](https://github.com/Ericismee/Azr/actions/workflows/ci.yml/badge.svg)](https://github.com/Ericismee/Azr/actions/workflows/ci.yml)
[![Stars](https://img.shields.io/github/stars/Ericismee/Azr?style=flat)](https://github.com/Ericismee/Azr/stargazers)
[![Forks](https://img.shields.io/github/forks/Ericismee/Azr?style=flat)](https://github.com/Ericismee/Azr/forks)
[![Downloads](https://img.shields.io/github/downloads/Ericismee/Azr/total?style=flat&label=downloads)](https://github.com/Ericismee/Azr/releases)
![Windows 11](https://img.shields.io/badge/Windows-11-0078D4)
[![License](https://img.shields.io/badge/license-PolyForm%20Noncommercial-64748b)](LICENSE.md)
</div>

> **Azr-HA** is a personal fork of [Ericismee/Azr](https://github.com/Ericismee/Azr) with extra, opt-in window options (Stage queue with up to 3 apps, minimize-to-queue, "hide top bar when maximized", compact track info on the Island) and fixes (mouse cursor in fullscreen games, Dock launches, Windows-key focus, Vietnamese typing in Launchpad).
> **[Download Azr-HA vip pro 6 installer (.exe)](https://github.com/HoangAnh-ToiChoi/Azr-HA/releases/download/vip-pro-6/Azr-HA-vip-pro-6-Setup-Windows11-x64.exe)** · double-click to install · or the [vip pro 6 portable ZIP](https://github.com/HoangAnh-ToiChoi/Azr-HA/releases/download/vip-pro-6/Azr-HA-vip-pro-6-Windows-x64-Portable.zip). All credit for Azr goes to its original author; licensed under PolyForm Noncommercial (see [LICENSE.md](LICENSE.md)).

> **New in vip pro 6:** one background choice on the Dock page of Settings now changes the Dock, Control Center, Win+V and desktop widgets together · widgets and Control Center pages keep the same glass as the Dock on battery saver · the Dynamic Island battery turns yellow on battery saver, like the menu bar · full-size Dock icon for games such as Delta Force
>
> **Also in vip pro 5:** Alt+Tab back into CS2 now puts its window in place before the game gets the focus, so the mouse should line up with the picture (stretched resolutions such as 1600x1200).
>
> **Also in vip pro 4:** Control Center pages for Wi-Fi (password typed right in Azr), Bluetooth, sound, focus, sharing and display, plus its own Win+P panel · a calendar panel with your notifications (off by default) · three matching glass themes · Dock badges for unread messages · apps that reopen off screen are pulled back · one Dock icon per app (Zalo, Docker, League of Legends), and a missing icon is loaded again · lighter when idle.
>
> **Also in vip pro 3:** the Dock's Downloads stack opens your real Downloads folder, even when it was moved to another drive · minimizing several apps at once (Win+M) no longer makes windows flicker endlessly · Docker opens from the Dock even when it is not running yet · Dock right-click → Open starts games through their launcher (Delta Force).
>
> **Also in vip pro 2:** right-hand window strip with *Auto-hide* or *Keep windows* (always visible, hides for fullscreen video and games) · every queue card stays live (Discord, Chrome…), not only the first · smoother app switching from the queue and the Dock (build 1.3 Dock flow restored) · windows no longer glued into one card after a game · windows thrown off screen are brought back · volume HUD follows the percent, Control Center shows the real level · in games, volume/brightness keys and Windows' own bar are left to Windows.

Azr is a desktop customization app for **Windows 11**, inspired by macOS. It adds a Dock, Dynamic Island, menu bar, quick controls, and desktop widgets, with appearance settings you can adjust to suit your workflow. Available in English and Vietnamese.

**[Download Azr-HA vip pro 6](https://github.com/HoangAnh-ToiChoi/Azr-HA/releases/download/vip-pro-6/Azr-HA-vip-pro-6-Setup-Windows11-x64.exe)** · [Share your desktop](https://github.com/Ericismee/Azr/discussions/3) · [Screenshots](#screenshots) · [Tiếng Việt](README.vi.md)

## Main features

- **Dock and Launchpad:** Access frequently used apps, browse your applications, and open Downloads or Recycle Bin. Customize icon appearance and enable magnification on hover.
- **Dynamic Island:** View the clock and access music controls, a timer, and a file shelf. Expand the panel to interact with it, then return it to a compact view.
- **Menu bar and quick controls:** View system status and access sound, display, and connectivity controls. Arrange the controls around the settings you use most.
- **Desktop widgets:** Keep a clock, calendar, battery status, and system usage visible on your desktop.
- **Search and window tools:** Find applications, switch between windows, and assign actions to screen corners.
- **Appearance customization:** Choose light or dark themes, glass surfaces, transparency, colors, and icon styles. Adjust the Dock, icon corners, and menu logo using a built-in symbol or your own image.

## Screenshots

<details>
<summary>Click to view screenshots</summary>

<p align="center">
<a href="docs/assets/settings-appearance.png"><img src="docs/assets/settings-appearance-preview.jpg" alt="Azr appearance settings"></a>
<br><em>Figure 1. Azr settings on the desktop.</em>
</p>

<p align="center">
<a href="docs/assets/quick-controls.png"><img src="docs/assets/quick-controls-preview.jpg" alt="Quick controls"></a>
<br><em>Figure 2. Azr quick controls in use.</em>
</p>

<p align="center">
<a href="docs/assets/dynamic-island-media.png"><img src="docs/assets/dynamic-island-media-preview.jpg" alt="Dynamic Island media controls"></a>
<br><em>Figure 3. Dynamic Island on the desktop.</em>
</p>

<p align="center">
<a href="docs/assets/launchpad.png"><img src="docs/assets/launchpad-preview.jpg" alt="Launchpad"></a>
<br><em>Figure 4. Azr Launchpad with installed apps.</em>
</p>

<p align="center">
<a href="docs/assets/quick-search.png"><img src="docs/assets/quick-search-preview.jpg" alt="Quick Search"></a>
<br><em>Figure 5. Quick Search shown on the desktop.</em>
</p>

</details>

*What does Azr look like on your desktop? [Share your setup](https://github.com/Ericismee/Azr/discussions/3).*
## Resource usage

![Azr processes in Task Manager](docs/assets/process-memory.png)

In this Task Manager snapshot, Azr shows **6.6 MB** of memory and **0.1% CPU**, while its recovery companion shows **0.6 MB** and **0% CPU**—about **7.2 MB combined at that moment**. This is a single observation, not a benchmark or a fixed requirement. Usage changes with your setup and activity, and the displayed figures do not include every graphics or system memory cost. Download size is separate from runtime RAM.

## Download and run

**[Download the Azr-HA vip pro 6 installer for Windows 11 x64](https://github.com/HoangAnh-ToiChoi/Azr-HA/releases/download/vip-pro-6/Azr-HA-vip-pro-6-Setup-Windows11-x64.exe)**. Double-click it: Azr-HA installs to `%LOCALAPPDATA%\Programs\Azr-HA` without admin rights, adds a Start menu shortcut and can be removed from Settings → Apps.

Prefer no installer? Use the **[vip pro 6 portable ZIP](https://github.com/HoangAnh-ToiChoi/Azr-HA/releases/download/vip-pro-6/Azr-HA-vip-pro-6-Windows-x64-Portable.zip)**: extract the whole archive, then open `azr.exe`. To start it with Windows, turn on *Start at login* in Settings.

The files are unsigned: if SmartScreen warns, choose *More info → Run anyway*. Each [release](https://github.com/HoangAnh-ToiChoi/Azr-HA/releases/latest) lists their SHA-256. With default settings Azr-HA uses about 25–30 MB of RAM; with live previews in the queue turned on, up to about 75 MB.

The original Azr by its author, with installers, is at [Ericismee/Azr](https://github.com/Ericismee/Azr/releases/latest). See the [build guide](docs/BUILD.md) for source builds.

## Configuration and privacy

Autostart, taskbar takeover, clipboard history, online lyrics, and local file sharing are **off by default**. Your settings live in `%APPDATA%\Azr`. The companion process helps restore the taskbar when takeover is enabled and Azr stops unexpectedly.

Online lyrics use an external service. Local file sharing uses unencrypted HTTP and should only be enabled on a trusted network. For a first trial, Windows Sandbox is a convenient option. Uninstall the Setup version through Windows Settings → Apps → Installed apps → Azr. For the portable version, disable autostart, exit the app, and delete the extracted folder. Remove the profile separately if you also want to erase settings.

## Feedback and contributions

Share a screenshot and your favorite settings in the [Desktop Showcase](https://github.com/Ericismee/Azr/discussions/3). Join [Discussions](https://github.com/Ericismee/Azr/discussions) for questions and ideas, or open an [Issue](https://github.com/Ericismee/Azr/issues) to report a reproducible bug.

If Azr has earned a place on your desktop, consider starring the repository so you can find it again.

[![Star history](https://api.star-history.com/svg?repos=Ericismee/Azr&type=Date)](https://www.star-history.com/#Ericismee/Azr&Date)

## License

[PolyForm Noncommercial 1.0.0](LICENSE.md) · [Third-party components](legal/THIRD-PARTY-LICENSES.md)

Azr is an independent Windows project, not affiliated with Apple or Microsoft. Its glass effects are implemented for Windows.

<p align="center">
  <a href="https://ericismee.github.io/Azr/"><img src="docs/assets/buy-me-a-coffee.svg" width="280" alt="Buy me a coffee — Support Azr"></a>
</p>
