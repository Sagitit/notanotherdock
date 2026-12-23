<div align="center">

<img src="assets/icon-256.png" alt="" width="84">

# Not Another Dock

A free, open-source dock for Windows 11. Keep apps, widgets and system controls on the left, right or bottom of your screen.

**[Download for Windows 11](https://github.com/Sagitit/notanotherdock/releases/latest/download/NotAnotherDock.exe)** &nbsp; · &nbsp; [Release notes](https://github.com/Sagitit/notanotherdock/releases/latest) &nbsp; · &nbsp; [User guide](GUIDE.md)

[![Dock icons magnify as the pointer moves across them. Watch the silent trailer.](docs/tour/dock.jpg)](https://sagitit.github.io/projects/not-another-dock/media/trailer.mp4)

[▶ Watch the silent trailer](https://sagitit.github.io/projects/not-another-dock/media/trailer.mp4) &nbsp; · &nbsp; [Try it in your browser](https://sagitit.github.io/projects/not-another-dock/) &nbsp; · &nbsp; [Tour Settings](https://sagitit.github.io/projects/not-another-dock/media/settings.mp4)

</div>

## Getting started

1. Open **NotAnotherDock.exe**. Choose **Install** or **Just run it** to try it first.
2. Drag apps, files or folders onto the dock. Drop one pin onto another to group them.
3. Right-click the dock to open **Settings**. Choose **Profiles** to try Compact, Focus or Left rail.

The standalone build uses Minisign for updates. It lacks a Windows Authenticode certificate, so SmartScreen may show an unknown publisher warning. [Installation and updates](GUIDE.md#getting-started)

## New in 1.5.0

| Genie minimize | Search that forgives typos |
| --- | --- |
| [![A window stretches down to its dock icon, pours into it and comes back out](docs/tour/genie.gif)](https://sagitit.github.io/projects/not-another-dock/#new) | [![Typing wekend in the dock finds an app called Weekend Plans](docs/tour/search-typo.png)](GUIDE.md#dock-search) |
| Windows stretch down to their icon and pour in. *Shown in slow motion.* | `taskman` finds Task Manager, `exel` finds Excel and `vsc` finds Visual Studio Code. |

- **Icons** — Try **Raised**, a new style with chunky tiles. **Clear** is now see-through glass, and the styles suit far more apps.
- **Previews** — The highlight and the panel glide as you move from window to window and app to app.
- **Stability** — Fixed a crash that could close the dock while a music player or browser was open.

[Everything new in 1.5.0](https://github.com/Sagitit/notanotherdock/releases/tag/v1.5.0)

## Inside the dock

| [Profiles](GUIDE.md#desktop-profiles-and-backups) | [Search](GUIDE.md#dock-search) | [Appearance](GUIDE.md#customizing) |
| --- | --- | --- |
| [![Layout presets and backups](docs/tour/profiles.png)](docs/tour/profiles.png) | [![Search shortcut, placement and learning controls](docs/tour/search.png)](docs/tour/search.png) | [![Eight icon styles, shapes and magnification](docs/tour/appearance.png)](docs/tour/appearance.png) |
| Save layouts, switch presets and back up pins. | Find apps, files and settings with a shortcut you choose. | Pick from eight icon styles, then set the shape, size and magnification. |

*Select a screenshot to enlarge it. Profiles and Search were captured with version 1.4.9, the rest with 1.5.0. The apps in the pictures are made up.*

- **Windows** — Hover over an app to preview its windows. Click a preview to switch, or close it directly.
- **Widgets** — Resize media controls, weather, resource monitors and [usage widgets](GUIDE.md#usage-widgets) beside your apps.
- **Quick Settings** — Click the volume icon to change audio devices, adjust brightness or rearrange tiles.
- **Displays** — Show a dock on each monitor, reserve space for maximized windows or let the dock hide when a window needs room.

## Building from source

With the [Rust GNU toolchain](https://rustup.rs) on Windows, run `cargo build --release`. The executable is written to `target\release\not-another-dock.exe`. [Build notes](GUIDE.md#building-from-source)

## Support

[Report a bug](https://github.com/Sagitit/notanotherdock/issues) · [Known limits](GUIDE.md#known-limits) · [Optional diagnostics](GUIDE.md#support-diagnostics) · [Privacy](PRIVACY.md) · [Signing](GUIDE.md#code-signing-policy) · [Apache 2.0](LICENSE) · [Credits](GUIDE.md#credits)
