# Not Another Dock user guide

[Overview](README.md) · [Controls](#using-it) · [Features](#features) · [Profiles](#desktop-profiles-and-backups) · [Keyboard](#keyboard-controls) · [Building](#building-from-source) · [Diagnostics](#support-diagnostics)

## Getting started

1. Download **NotAnotherDock.exe** from the [latest release](https://github.com/Sagitit/notanotherdock/releases/latest).
2. Double-click it and choose **Install**. It goes in your own apps folder (no admin needed) and starts. Choose **Just run it** to run it without installing.
3. Right-click the dock and choose **Start with Windows** to keep it. In **Settings > Behaviour > How it starts** pick **Normal** (with your other startup apps), **Early** (before them, without their wait) or **Service** (a small Windows service starts the dock the moment you sign in, before anything else). Service asks for your OK in a Windows prompt.

Installed standalone builds can check for new versions in **Settings > About**. With **Automatic updates** on, the dock downloads a new release, verifies the detached Minisign signature with an embedded public key, checks the GitHub SHA-256 digest and embedded version, and installs it when you're away from the PC or the next time the dock starts. Missing or invalid signatures prevent installation. Versions through the original v1.4.6 release lack this check. Install the first protected version from a trusted source. Store builds get updates through Microsoft Store. To uninstall, open **Settings > Apps > Installed apps**, find Not Another Dock and choose **Uninstall**.

> [!NOTE]
> Standalone releases use Minisign for updates and lack a Windows Authenticode certificate. SmartScreen may show an unknown publisher warning. If Defender reports a threat, leave the flagged file quarantined while it is investigated.

> [!TIP]
> Set the Windows taskbar to auto-hide, or right-click the dock and choose **Hide Windows taskbar**, so only the dock shows.

## Using it

| Do this | And this happens |
|---|---|
| **Click** an app | Opens it, brings it to the front, or minimizes it. With several windows, each click shows the next one. |
| **Middle-click** an app | Opens a new window. |
| **Right-click** an app | App tasks and frequent or recent items when Windows provides them, plus New window, Keep in dock / Unpin and Close. |
| **Drag** an icon | Drop between icons to reorder them. Drop a pin onto the centre of another pin to group them. Drag an open app left of the divider to keep it, or drag a pinned icon up and off to remove it. |
| **Drop** a file, shortcut or app on the dock | Pins it where you let go. Dropped on the Recycle Bin, it's recycled. |
| **Right-click** the dock | Settings, Auto-hide, Start with Windows, Quit. |
| **Click** the time | The calendar with your notifications. A small dot after the time means you have some. |
| **Click** network or volume | Quick Settings. Scroll on them to change the volume. |
| **Click** the **^** button | Hidden tray icons. Drag one onto the dock to keep it next to the clock. |
| **Right-click** a tray icon | The app's own menu, as glass. |
| **Drag** a widget | Moves it to either side of the apps. Drag its outer edge to resize it; right-click it for its options. |
| **Scroll** on a small widget | Shows its other items, sliding up or down. |

## Features

**Window previews.** Rest the mouse on an open app and a live picture of each of its windows pops up above it. A minimized window uses its last available picture. Click a picture to switch to that window, or its × to close it. Turn off with "Show window previews" in the right-click menu.

**Magic-lamp minimize.** A minimizing window bends into a funnel and pours into its dock icon; click the icon and it pours back out. While it's on, Windows' own animations stay on for maximizing, opening and closing windows; Windows' minimize animation is only switched off for a moment around each minimize the dock sees coming (a dock icon click, a minimize button, Win+D, Win+M or Win+Down), so the two never play on top of each other. Turn off with "Magic-lamp minimize effect" to use Windows' own minimize animation.

**Clock and tray.** The clock and tray sit beside the apps on a separate glass island. It shows the tray icons you chose to show in Windows' taskbar settings. The rest wait behind the ^ button, in a small popup like Windows' (click, right-click and tooltips go to the app). Drag an icon out of the popup onto the dock to keep it next to the clock, or drag one off the island to hide it again; Windows' taskbar settings follow. Right-click a tray icon and its app's menu opens as a glass menu. This works for apps that use Windows' standard menus and for apps such as Discord that draw their own; Steam's can't be read, so it keeps its own look. To get each app's original menu with all its commands and submenus instead, turn on **Use original tray menus** under **Clock & tray**.

**Laptop brightness.** If the display does not support DDC/CI, the dock tries the built-in panel brightness controls exposed by the Windows display driver.

**Quick Settings.** Click network, volume or battery to open Quick Settings. Use the pencil or **Edit Controls** to add or remove buttons, drag a button to move it, or pull its bottom corner to resize it. Let go to pick the nearest size. Buttons include Wi-Fi, Bluetooth, mute, HDR, power mode, dark mode, night light, screen snip, project, cast, accessibility and live captions. Right-click a button, or click the arrow on a wide one, to see what's behind it: Wi-Fi networks, Bluetooth devices, sound, displays, power mode, a second screen or the player. Choose which sliders appear in **Settings → Quick Settings**. You can adjust volume, the microphone and brightness on supported screens. Use the arrow beside volume or the microphone to switch devices. Right-click the dock icons for settings.

**Keyboard language.** With two or more keyboards set up in Windows, the dock shows the one the app in front types in next to the clock, with the same letters as Windows' taskbar (ENG, DEU, ع). Click it to pick another, or keep using Win+Space. Right-click it for language settings. Turn it off with **Settings → Clock & tray → Show keyboard language**. An app that runs as administrator only changes with Win+Space.

**Calendar and notifications.** The time and date open the dock's own calendar, which rises out of the dock with your notifications on top. Click a notification to open its app or, for some Windows alerts, the page it’s about. If the dock can’t find anything to open, the notification stays in the list. Dismiss it with the × that appears on hover or by swiping it to the right, or use Clear all. The arrows, the mouse wheel or the arrow keys change the month, and the bell opens Windows' notification centre. Right-click the time for date/time settings, Task Manager and Show desktop. Panels close when you click their icon again or click elsewhere. Turn the whole island off with "Show clock and tray".

**Widgets** (Settings › Widgets). Now playing shows the song, its cover with the playing app's logo, and the play buttons. Scroll over the widget to switch between playing sources. Click the song to bring the player forward. Drag the bar below the controls to adjust the player's audio session. The bar hides when Windows can't match the player to a session on the default output. Use Quick Settings for system volume. Turn it off under **Widgets > Now playing**. **Weather** shows the temperature and sky for your city (from Open-Meteo, no account needed); in its panel, click the temperature, an hour or a day to see more. **Resources** shows CPU, memory, graphics and network use; click it for Task Manager. **Stocks** shows prices and today's change for the symbols you choose (from Yahoo Finance), taking turns when they don't all fit. **Notifications** shows how many are waiting and the newest app's logo. **BatteryHub** shows the battery of each wireless keyboard, mouse or headset the BatteryHub app tracks. **Steam downloads** appears only while Steam downloads or updates a game, with its progress. Drag a widget to move it to either side of the apps, drag its outer edge to resize it (in the top bar, its left edge), and right-click it to remove it or open its settings. While you resize, the glass follows the mouse and what's inside glides to its new place: items that now fit fade in, and items that no longer fit fade out. After you resize, the widget can grow to keep the chosen weather details or number of values visible as they change. Past its smallest or largest size the glass stretches a little, like a rubber band, and springs back when you let go. A widget too small to show everything shows as many items as fit; scroll on it to see the others (stocks also take turns by themselves, waiting while the mouse is on them; turn that off with **Scroll by itself** under **Widgets > Stocks**). BatteryHub can include devices you hid from the taskbar in BatteryHub.

**Desktop widgets.** Move the pointer to the bottom right corner of a widget that comes in more than one size. Drag the corner and let go at the size you want. In a right-to-left layout, use the bottom left corner. You can also right-click the widget to choose a size.

**Drag to pin** (Settings › Dock › Apps & previews, on by default). Drag a file, folder, shortcut or app from Explorer, the desktop or Start onto the dock. The icons make room, and it's pinned where you let go.

**Missing apps.** After repeated checks over at least two minutes, the dock hides missing app pins and remembers their launch arguments and folder positions. They return automatically when the app is detected again. Right-click the dock and choose **Restore missing pins** to bring them back sooner.

**Dock folders.** Hold one pin over the centre of another to preview their folder, then release to group them. Drag onto an existing folder to add another pin. The translucent folder shows up to four app icons until you click it to open the full grid. Edit the name in the flyout and press Enter. Drag a tile back onto the dock or use **Move to dock** to move it with the keyboard. The pin animates into place, and a folder with one remaining app becomes a regular pin. Choose **Ungroup folder** to bring all its pins back.

**Pill spacing.** Open **Settings → Appearance → Shape & spacing → Space between pills** to adjust the gaps around the apps, widgets, and clock and tray. Set it to **0** for one continuous dock with faint dividers between sections.

**Recycle Bin** (Settings › Dock › Apps & previews, off by default). Adds the Recycle Bin at the end of the dock. Its icon shows whether it's empty or full. Click it to open it, drop files on it to recycle them, or right-click it to empty it (Windows asks first).

### Dock search

Choose a shortcut in **Settings › Search**. Shortcuts start off. Choosing **Win** replaces the Start menu on a solo key release. You can also choose Alt+Space, Ctrl+Space or Ctrl+Alt+Space if available. With the Windows settings source on, search for shutdown, restart, sleep, lock or sign out. Confirmation appears in the results with Cancel selected. With apps on, you can also find installed Windows tools such as Disk Management and Event Viewer.

On the bottom dock, search opens in place of your apps and keeps the side widgets and clock visible. Choose **Settings → Search → General → Search placement → Hide side pills** to hide the other pills and center search on the screen. In either layout, search can be wider than the app strip so you have room to read the results. They slam into the dock as search opens and come back out as it closes (with **Reduce motion** on, they fade). Choose **Floating** for a separate field with results below it. **Show result icons** is on by default. Photos use cached Windows thumbnails when available. Other files use their registered type icons. Apps and Windows settings appear before indexed file, folder and document content matches. Each source can be switched off. The closest result to the field is selected first. Use ↑ and ↓ to move through results and Enter to open. You can also click a result. Esc, clicking away, or repeating the shortcut restores the dock. Set the maximum from 1 to 15 results (default 6). Use the wheel or arrows if the screen is short.

Search forgives small slips. `exel` or `ecxel` finds Excel, `tak manager` finds Task Manager, `setings` finds the settings pages and `budegt` finds a file called Budget. Words can be in any order, and the starts of words work for apps: `vsc` finds Visual Studio Code and `taskman` finds Task Manager. Apps and settings come first, then files by name, then files that only contain the text. While you type, the list keeps its height and shrinks once you pause. Words of 3 to 6 letters may have one wrong, missing, extra or swapped letter, and longer words two. A single three-letter word is only guessed for apps and settings, and numbers are matched as typed. For files in the Windows index, a wrong or missing letter right at the start of a word can't be found, and the 1,000 most recently changed candidates are compared. Text inside documents is matched as typed.

Right-click an app or press **→** on a selected result to see actions. **←** or **Esc** returns to the results. Use **Ctrl+→** to move the caret when an app is selected. Packaged apps link to their Windows settings. Desktop apps with a known executable offer file properties. Windows handles administrator approval. Uninstall opens Installed apps. Available actions depend on the target Windows provides.

Search learns from apps you open through it. For local files and folders, turn on **Settings > Search > General > Learn from files and folders**. Each type of history has its own switch and clear button. **Show frequent items** displays up to five suggestions before you type, within your result limit. File suggestions require the **Files and folders** source. Recent choices carry more weight, and exact matches keep priority.

Under **Settings > Search > Sources**, use **Indexing options** to manage Windows indexing locations and file types. **App index** refreshes the list of installed apps. **Open file location** selects the local file in Explorer or opens the package folder when available.

**Liquid glass.** Choose **Settings → Appearance → Background → Glass type → Liquid glass**. **Same glass everywhere** starts on. Turn it off and use **Change the glass of** to pick Dock, Menus, Search, Quick settings, Notification Center or Widgets. Widgets covers pop-ups, the top bar and desktop widgets. Widgets in the dock follow Dock. Adjust edge bending, blur, tint strength, edge highlight and colour boost. Sliders you leave alone follow the dock. Choose **Match** to make a part follow the dock again. **Light follows the mouse** belongs to the dock.

**Appearance > Icons** has separate toggles and delays for app and widget labels. **Clock & tray** controls labels for the clock, Quick Settings and tray.

### Search add-ons

Turn on **Settings > Search > Sources > OneDrive and SharePoint**. Type at least three characters to search synced names alongside regular results. To focus on synced libraries, try `work budget`, `onedrive budget` or `sharepoint budget`. All three search the same locations. The first result opens Microsoft 365 in your browser. Local filenames appear below even when Files and folders and File contents are off. If a synced library is missing, paste its local Explorer path into **Extra sync folder**. The fallback checks up to 50,000 entries for up to five seconds per search session. Search flags incomplete scans. Clearing the query cancels an unfinished scan. Use the browser result for documents available only online. These prefixes take priority over custom shortcuts while enabled.

Under **Settings > Search > Add-ons**, enable the calculator and converter. Try `=3*(4+5)` or `10 km to mi`. Spaces are optional, and `10lb to 4 kg` is read as 10 lb in kg. Press Enter to copy the result. The shortcut builder takes a name, keyword and HTTPS URL with a `{query}` placeholder. For example, save this as `docs.json` in **Manage add-ons** or enter the same values in the builder.

```json
{"name":"Microsoft Learn","keyword":"docs","url":"https://learn.microsoft.com/search/?terms={query}"}
```

Reopen search and type `docs windows composition`. Choosing the result opens the URL in your browser. To share the shortcut, share its JSON file. Check the destination before adding a shortcut. Remove the file to disable it.

### Desktop behaviour

**Auto-hide.** The dock slides off-screen once the mouse leaves it. Push the mouse to the bottom edge of the screen, under the dock, to bring it back. With **smart hide** (on by default) it only hides when a window is in its way, such as a maximized app. Turn that off with "Only hide when a window is in the way" to always hide.

**OLED care** (Settings › Behaviour › Screen, off by default). The dock drifts a few pixels every couple of minutes and dims after two minutes without mouse or keyboard input, so nothing stays lit in one place.

**Icon themes.** Choose automatic, light or dark for the space around a logo. Icons with their own solid background keep their colours.

**Icon styles.** Choose a style and shape in Settings › Appearance. Freeform uses the original artwork and remembers your shape until you switch back. Mono and Material You also offer a choice of tint.

**Hover.** Turn off **Slide hover highlights** to move the highlight instantly between playback controls and tray buttons.

**App alerts.** When Windows allows notification access, a new notification for a background app turns its running indicator amber and keeps its icon bouncing until the app comes to the foreground or the notification is dismissed. Bringing the app to the foreground clears the amber indicator without dismissing anything in Notification Center. A new notification can alert you again. Reduce motion disables the bounce. Existing notifications can show amber at startup without bouncing.

**Animations.** Settings › Animations sets the speed of everything at once, or of each part on its own: dock icons, pop-ups, the magic lamp and more. **Reduce motion** swaps big moves for short fades.

**Dock position.** Choose Bottom, Left or Right. Side docks stack apps, widgets, tray icons and the clock vertically. They use floating search, and Liquid glass and Steady blur look the same there as along the bottom. Drag the top or bottom edge of a side widget to show more or fewer details, or choose **Detail** in its widget settings. Available sizes depend on the data. Both sides share detail settings and keep bottom widths separate.

**Maximized windows.** Enable **Keep maximized windows above the dock** to reserve the chosen edge. This turns off auto-hide. Switching on auto-hide gives the space back to Windows. Full-screen apps can still cover it.

**Hide Windows taskbar.** Right-click › **Hide Windows taskbar** to hide it while the dock runs. It comes back when you untick it or quit the dock.

**Several screens.** **Settings › Behaviour › Displays** › Main display, All displays, or one specific display (numbered left to right). With a dock on every display, tick **Each dock shows only apps on its display**. Each dock then lists just the windows on its screen, and pinned apps always show. Docks appear and disappear by themselves as screens are plugged in or removed.

## Customizing

### Desktop profiles and backups

Open **Settings → Profiles**. Use **Save a profile** to name a desktop setup and **Switch profile** to return to it. A profile is a manual snapshot of the layout, appearance, widgets, pins, clock area, app visibility and hiding preferences. Save it again to keep later edits. Switching preserves search preferences, Windows taskbar ownership and update settings. Profiles do not switch automatically with Windows virtual desktops.

**Compact** uses smaller icons along the bottom. **Focus** hides the dock until you reach the bottom edge. **Left rail** keeps the dock visible on the left. These presets preserve the pin order.

**Back up now** creates a dated settings copy. **Restore backup** opens that collection. Before a profile, preset, import or restore changes settings, the dock saves a recovery copy. Standalone backups and profiles are in the Backups and Profiles folders under `%APPDATA%\HarborDock`. The Store build uses `%LOCALAPPDATA%\HarborDock.Store`.

Use **Export settings** and **Import settings** for full settings and pins. Import also accepts a complete config.json. Exports can contain personal paths, widget preferences and launch arguments. Keep them private and import only files you trust. Installed apps, shortcut files, search history and Windows startup registration are separate.

### Keyboard controls

In Settings, **Ctrl+F** focuses search, **Ctrl+Page Up/Down** switches pages and **Ctrl+Tab** switches sections. **Tab** and **Shift+Tab** move through available controls. Use **Enter** or **Space** to activate a control and the left and right arrows to adjust sliders. In setup, Tab moves through choices, Enter selects and the left and right arrows change pages.

Right-click the dock and choose **Settings…**. The settings window follows Windows 11's own Settings app: Mica, light and dark themes, your accent colour. It has pages for appearance, behaviour, the clock and tray, animations, displays and Quick Settings, and every change applies instantly.

Everything is also in a plain settings file, `%APPDATA%\HarborDock\config.json` (About › Settings file). See `HOW-TO-CUSTOMIZE.txt` in the same folder for an explanation of each setting.

## Building from source

You need [Rust](https://rustup.rs) (GNU toolchain). From this folder:

```powershell
cargo build --release
```

The program is written to `target\release\not-another-dock.exe`. If the build fails with long-path errors, pick a short build folder first:

```powershell
$env:CARGO_TARGET_DIR = "C:\hd-build"
cargo build --release
```

## Usage widgets

Turn on **Codex Usage** or **Claude Usage** in **Settings → Widgets**. Select **Open guide** in the widget's settings for local setup instructions. A wide widget shows the 5-hour percentage above the weekly percentage. Drag its outer edge to change its width, and scroll over a compact widget to switch windows. Click the widget for reset countdowns and the age of the last reading. An em dash means that window has no current reading. The widget uses the provider's desktop app icon when Windows can find it.

**Codex Usage.** Install a current Codex CLI and sign in to it with ChatGPT. The dock finds `codex.exe` through your Windows `PATH` or a standard global npm installation. Restart the dock after installing the CLI or changing `PATH`. While the dock is visible, Not Another Dock runs the Codex app server over local stdio to request quota information about every five minutes. [Codex App Server rate limits](https://learn.chatgpt.com/docs/app-server#6-rate-limits-chatgpt)

**Claude Usage.** If you're signed in to Claude Code in a terminal on this PC, the widget asks Anthropic for your plan's usage with that sign-in, every five minutes, so there is nothing to set up. Turn off **Ask Claude with your sign-in** in the widget's settings to use only the readings saved on this PC. Those come from the Claude desktop app's own usage history (the app checks only if you right-clicked its tray icon in the last 24 hours, and the widget keeps its last reading until that window must have reset) or from the optional status line helper below.

**Status line helper.** **Open guide** also saves the [PowerShell status line helper](docs/claude-usage-statusline.ps1) under `%USERPROFILE%\.not-another-dock\usage` and provides the correct path to use in an example `statusLine` entry. If you already have a status line, keep your existing command. A PowerShell status line can call the helper in the same script with `-StatusLineJson $json -SnapshotOnly` after reading Claude Code's stdin into `$json`.

```json
{
  "statusLine": {
    "type": "command",
    "command": "powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File \"C:\\Users\\you\\.not-another-dock\\usage\\claude-usage-statusline.ps1\""
  }
}
```

If you used the earlier example, replace its `statusLine.command` with the updated command. `RemoteSigned` applies to the PowerShell process started by the status line command. If your organization uses Group Policy to block the helper, ask your administrator about a permitted status line helper.

Claude Code provides subscription rate limits after the first response in an eligible session. The helper saves only the 5-hour and 7-day percentages, reset timestamps, and observation time in `%LOCALAPPDATA%\HarborDock\claude-usage.json`. The dock displays the last saved reading and its age. To stop saving readings, remove the helper from your status line. You can also delete the snapshot file. [Claude Code status line data](https://code.claude.com/docs/en/statusline#available-data)

## Window preview storage

New configurations keep previews in memory by default. Existing saved choices are preserved. Turning on **Settings → Dock → Apps & previews → Keep previews in memory only** clears saved window images and disables disk caching. With this option enabled, minimized windows may lack a preview after the dock restarts. Otherwise, the dock limits saved previews to 64 MiB and prunes images older than three days while running.

## Support diagnostics

For a standalone preview, run `.\packaging\preview.ps1` on Windows. It reads the public diagnostics address from [the Windows build configuration](.github/workflows/windows-build.yml), verifies the opt-in control in Settings and checks the compiled executable. For local-only recording, leave `HARBOR_DIAGNOSTICS_ENDPOINT` unset and use the regular Cargo build above.

Use **Settings → About → Diagnostics** to opt in. In a standalone build configured for delivery, the dock sends an initial batch about 30 seconds after restart and then sends new events to its private GitHub support inbox about every five minutes. Detected failures automatically queue an earlier report with recent events. Opt-in survives restart. **Turn off** stops recording and clears queued events.

The report includes the dock version, Windows build, recent app events, startup and request timings, HTTP status, fixed failure categories, numeric Windows errors, graphics recovery, monitor count, and HDR and audio availability. Each recording has a random session ID. Memory and handle counts, numeric panic locations, icon failures, search errors and settings failures help narrow down problems. Automatic recording can recover up to 16 unsent events from the previous session. Use **Copy support log** to inspect it. The Store build and standalone builds without a delivery endpoint offer local recording and manual copying. See the [privacy policy](PRIVACY.md) for the fields and controls.

## Code signing policy

Standalone updates require a detached Ed25519 signature. This does not supply a Windows Authenticode certificate or remove SmartScreen warnings. [Sagitit](https://github.com/Sagitit) maintains the repository, reviews changes, and approves releases. The [Windows build](https://github.com/Sagitit/notanotherdock/actions/workflows/windows-build.yml) produces installer artifacts from this repository for signing.

See [release signing](packaging/signing/README.md) for staging, key protection and verification. For an additional Authenticode requirement, set `DOCK_UPDATE_SIGNER_SHA256` at compile time to the 64-character SHA-256 fingerprint of the expected signing certificate. In GitHub Actions, set it as a repository variable of the same name. The updater checks the file digest, embedded version, Windows Authenticode trust, and exact signer before it stages the installer and again before it runs it. If the signing certificate changes, distribute a new build with the replacement fingerprint through a trusted channel.

See the [privacy policy](PRIVACY.md) for the app's network requests and optional support diagnostics.

## Known limits

- The dock supports the bottom, left and right edges. The top edge is unavailable.
- Jump lists show the items apps add themselves; Windows' own recent-files lists aren't read yet.
- Steam's tray menu keeps its own look (Steam turns off the accessibility interface needed to read it).

## Credits

Built with the help of AI ([Claude Code](https://claude.com/claude-code), reviewed by [Codex](https://github.com/openai/codex)). Found a bug? [Open an issue](https://github.com/Sagitit/notanotherdock/issues).

<div align="center">

<sub>Made for Windows 11 · Rust + Windows Composition</sub>
</div>
