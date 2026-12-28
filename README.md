<div align="center">

<img src="assets/icon-256.png" width="72" alt="">

# Not Another Dock

**A free, open-source dock for Windows 11**

Pin your apps, search your files and control what's playing from the bottom or either side of your screen.

[![A Windows desktop with a weather widget, magnified app icons, system tray and clock. Click to watch the silent trailer.](docs/tour/dock.jpg)](https://sagitit.pages.dev/projects/not-another-dock/media/trailer.mp4)

**[Download for Windows 11 (.exe)](https://github.com/Sagitit/notanotherdock/releases/latest/download/NotAnotherDock.exe)** &nbsp; · &nbsp; **[Try the browser demo](https://sagitit.pages.dev/projects/not-another-dock/)** &nbsp; · &nbsp; [Watch the trailer](https://sagitit.pages.dev/projects/not-another-dock/media/trailer.mp4)

[Release notes](https://github.com/Sagitit/notanotherdock/releases/latest) &nbsp; · &nbsp; [User guide](GUIDE.md) &nbsp; · &nbsp; [Keyboard controls](GUIDE.md#keyboard-controls) &nbsp; · &nbsp; [Report a bug](https://github.com/Sagitit/notanotherdock/issues)

</div>

## Try it without installing

1. Open **NotAnotherDock.exe** and choose **Just run it**. Choose **Install** to keep it in your Windows account.
2. Drag an app, file or folder onto the dock. Drop one pin onto another to make a group.
3. Right-click the dock and open **Settings → Profiles**. Try **Left rail** for a vertical dock or **Focus** to tuck it away until you reach the screen edge.

> [!NOTE]
> Windows SmartScreen may show “Unknown publisher” because the standalone build has no Authenticode certificate. The updater verifies releases with Minisign. [Installation and updates](GUIDE.md#getting-started)

## Switch windows and find files

| Minimize and restore | Search by typing |
| :--- | :--- |
| [![A window bends into its dock icon and expands back out, shown in slow motion](docs/tour/genie.gif)](GUIDE.md#features) | [![Typing wekend finds Weekend Plans in the dock](docs/tour/search-typo.png)](GUIDE.md#dock-search) |
| Click an app to send its window into the icon. Click again to bring it back. The animation here plays in slow motion. | Pick a shortcut in **Settings → Search**. Try `vsc` for Visual Studio Code, `taskman` for Task Manager or `exel` for Excel. |

**Several windows open?** Hover over an app to see its windows. Click a preview to switch, or use its × to close just that window. Middle-click the app to open a new one.

**Looking for a file?** Search can use the Windows index to find files by name or by words inside a document. You can also [enable the calculator and unit converter](GUIDE.md#search-add-ons). Type `10 km to mi` and press <kbd>Enter</kbd> to copy the answer.

## Make room for the things you use

| On the dock | What you can do |
| --- | --- |
| **Now playing** | Scroll over the widget to switch players. Click the song to bring its player forward. |
| **Widgets** | Keep weather, system load or [Claude and Codex usage](GUIDE.md#usage-widgets) beside your apps. Drag a widget's outer edge to resize it. |
| **Clock and tray** | Click the time for notifications and the calendar. Drag a hidden tray icon next to the clock to keep it visible. |
| **Quick Settings** | Click volume to switch audio devices or adjust brightness. Choose the pencil or **Edit Controls** to move buttons or drag a corner to resize them. |
| **Multiple displays** | Show a dock on each monitor. Reserve space for it or let Smart Hide move it out of the way when a window overlaps it. |

## Save a layout and change the look

In **Settings → Profiles**, choose **Save a profile** to capture your pins, widgets and appearance. Try the **Compact** preset for smaller icons along the bottom. Use **Switch profile** to get your layout back. Save the profile again to keep later changes.

[![Appearance settings with icon styles, shapes and magnification controls](docs/tour/appearance.png)](docs/tour/appearance.png)

Choose from eight icon styles, including **Raised** for thick tiles, **Glass** for full colour and **Clear** for transparent icons. Adjust the shape and magnification separately.

[Tour Settings](https://sagitit.pages.dev/projects/not-another-dock/media/settings.mp4) · [Save and restore profiles](GUIDE.md#desktop-profiles-and-backups) · [Customize the dock](GUIDE.md#customizing)

*The screenshots use fictional apps to demonstrate the dock.*

## Help and privacy

Check the [known limits](GUIDE.md#known-limits) or [open an issue](https://github.com/Sagitit/notanotherdock/issues/new). Include your dock version, Windows version and steps to reproduce the problem.

Diagnostics are off by default. Read [what a report contains](GUIDE.md#support-diagnostics), [how window previews are stored](GUIDE.md#window-preview-storage) and the [privacy policy](PRIVACY.md).

## Build from source

On Windows, use the [Rust GNU toolchain](https://rustup.rs) and run this from the repository root.

```powershell
cargo build --release
.\target\release\not-another-dock.exe
```

[Build instructions](GUIDE.md#building-from-source) · [Code signing](GUIDE.md#code-signing-policy) · [Apache 2.0 license](LICENSE) · [Credits](GUIDE.md#credits)
