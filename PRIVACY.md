# Not Another Dock privacy policy

## Information on your PC

Not Another Dock stores its settings and pinned apps in your Windows user profile. The dock uses Windows APIs to display apps, window previews, and system controls. Not Another Dock does not transmit your pinned apps or window previews.

New configurations keep previews in memory by default. Existing saved choices are preserved. With memory-only mode off, window previews and minimize animations can save local recovery images under %TEMP%\HarborDock\snaps. These images may show sensitive window contents. The cache counts minimized windows toward its 64 MiB limit. While running, the dock prunes images older than three days and removes closed-window images on refresh. Cleanup pauses when the dock exits. Turn on **Settings → Dock → Apps & previews → Keep previews in memory only** to clear cached window images and stop saving them. Minimized windows may then lack previews after a restart.

The optional Claude Usage widget reads `%LOCALAPPDATA%\HarborDock\claude-usage.json`. The Claude Code status line helper you configure saves only the 5-hour and 7-day percentages, reset times, and the time the helper wrote the snapshot. Changed readings are written at most once every 15 seconds, and unchanged readings at most once every five minutes while Claude Code is active. A reading without a reset time stays on screen, with its age, until its 5-hour or 7-day window must have reset. The widget reads that file locally. Remove the helper from your Claude Code status line to stop writing the file, or delete the file to clear its contents.

## Network requests

- Standalone builds contact GitHub for automatic update checks, installers and detached signatures. Verification uses an embedded public key. Turn off **Automatic updates** in **Settings → About**. The Store build uses Microsoft Store updates.
- The optional weather widget sends the city you enter and the coordinates returned for that city to Open-Meteo to fetch forecasts. The optional stocks widget sends the ticker symbols you configure to Yahoo Finance. Disable either widget to stop its requests. Their links can open external pages in your browser.
- The optional Codex Usage widget asks the installed Codex CLI for quota information using its existing ChatGPT sign-in. Codex CLI contacts OpenAI to fetch that information. The dock keeps only the displayed percentages, reset times, and reading time in memory. It sends no prompts and does not read or store Codex credentials. Turn off the widget to stop requests. [OpenAI privacy policy](https://openai.com/policies/privacy-policy/)
- With **Ask Claude with your sign-in** on (the default once you turn on the Claude Usage widget), the widget reads the Claude Code sign-in token in `%USERPROFILE%\.claude\.credentials.json` (or under `CLAUDE_CONFIG_DIR`) and sends it only to Anthropic (`api.anthropic.com`) to ask for your plan's 5-hour and 7-day usage, at most every five minutes while the dock shows. The dock keeps only the percentages, reset times and reading time in memory. It never saves, logs, renews or changes the token. Turn the option off in **Settings → Widgets → Claude Usage** to use only local readings. [Anthropic privacy policy](https://www.anthropic.com/legal/privacy)
- Those providers receive the information needed to respond to requests, such as your network IP address. See the [GitHub privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement), [Open-Meteo terms and privacy information](https://open-meteo.com/en/terms), and [Yahoo privacy policy](https://legal.yahoo.com/us/en/yahoo/privacy/index.html).

## Support diagnostics

Support recording starts only when you select **Start** or **Opt in** in **Settings → About → Diagnostics**. It captures the Not Another Dock version, the Windows build when available, and up to 128 recent app events. Each event contains a feature name, relative timing, and an outcome or numeric Windows error code. Covered areas include app and File Explorer launches, Quick Settings, brightness and HDR, power modes, Wi-Fi and Bluetooth, sound and microphones, graphics recovery, settings writes, weather and stocks, and the standalone updater. These details help the maintainer reproduce bugs and tell a missing Windows capability apart from a failed action.

Reports can flag a Rust panic, a slow Recycle Bin query, a window thread unresponsive for five seconds, its recovery time, and whether a laptop brightness operation succeeded. A panic report includes a numeric fingerprint of the source filename, source line and column, and whether it occurred on the UI thread or a worker. Panic text and file names are excluded. An interrupted session alone does not establish a crash.

Each recording gets a new random session ID. Reports from the same run share it. After an interrupted run, the next report can include that run’s ID for recovery. There is no permanent installation ID. Reports are marked standard by default. The maintainer can mark a test PC locally to separate its reports from standard reports.

While recording, the dock samples its own private memory, working set, peak working set, Windows handles, GDI objects and USER objects about once a minute. Reports include a baseline, hourly readings, significant increases, and readings at upload, panic or stall. The dock records fixed categories for missing or failed icon rendering, search provider errors and problems reading, saving or applying settings. These events are detected automatically. No free text or images are added.

Support reports also include dock startup time, monitor count, HDR and audio endpoint availability, graphics recovery outcomes, and the duration, HTTP status and fixed failure categories for weather and update requests. No usernames, window titles, paths, URLs, coordinates, city names, device names or IDs, network names, screenshots, clipboard contents, raw errors, widget inputs, quota readings, brightness values, or volume values are included. **Copy support log** lets you inspect a report locally or share it yourself.

The Store build keeps support reports local. In standalone builds configured for delivery, **Opt in** saves your choice across restarts. While running, the dock sends nonempty batches through Cloudflare about five minutes apart, with an initial batch about 30 seconds after restarting. Detected failures can trigger an earlier upload. Failed uploads retry with increasing delays. Reports go to a private GitHub repository accessible to the maintainer and authorized collaborators. Cloudflare uses the connecting IP address for rate limits and leaves it out of the GitHub report. See the [Cloudflare privacy policy](https://www.cloudflare.com/privacypolicy/) and [GitHub privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

While automatic diagnostics are on, the dock keeps a local checkpoint of up to 16 recent unsent structured events. It refreshes the checkpoint about every five seconds when events change. After a restart, a report can include recovered events marked as coming from the previous session and can flag a session that ended without a clean shutdown. A crash can still lose events recorded since the last checkpoint. The checkpoint contains no crash dump, stack trace, or Windows event log.

**Turn off** disables automatic recording for future launches and clears unsent events and the checkpoint. A request already in progress can still complete. **Discard recording** clears an active local recording. For questions about a report already sent, contact the maintainer below.

Not Another Dock separately keeps a capped local maintenance log in its temporary folder for startup, graphics recovery, and updater troubleshooting. The app does not attach that file to support reports.

## Contact

For privacy questions, contact the maintainer, [Sagitit](https://github.com/Sagitit). Please keep personal details out of public GitHub issues.

## Dock search

The dock looks up apps in the Windows shell, matches a built-in list of Windows settings, and queries the Windows Search index for names and document contents. You can disable each source. While search is open, the dock keeps up to 12 recent index queries and their matches in memory for reuse within ten seconds. Search terms and results are excluded from diagnostics. Typed queries are never written to disk by the dock.

**Learn from app launches** is on by default. When Windows accepts an app or tool launch from Search, the dock saves a hashed app identifier, a decaying score, the hour it was last used and the length of a matching name prefix in `search-usage.json` beside your settings. The file holds up to 64 entries. Identifiers can be matched to known apps. The dock uses only installed apps, ignores scores after 90 days of inactivity and prunes expired entries on the next recorded launch. It does not track activity outside Search. In **Settings > Search > General**, turn learning off to stop recording and using scores, hide frequent items independently, or use **Clear app history** to delete the stored scores.

**Learn from files and folders** is off by default. When enabled, Search remembers up to 64 files and folders you successfully open through it on local fixed drives, including locally synced folders. It saves paths, item types and the same ranking data as app history in `search-files.dat` beside your settings, encrypted with Windows Data Protection for your account. Scores expire after 90 days of inactivity and expired entries are removed on the next recorded file or folder launch. Search checks that suggestions still exist before displaying them. Turning this switch off stops recording and using these scores. **Clear file and folder history** removes the saved history without changing your files or app rankings.

Optional OneDrive and SharePoint search uses the Windows index, registered sync folders and any extra local folder you specify. A fallback reads directory entries and keeps names and paths in memory while search is open. It does not read document contents or save a file list to disk. Choosing the Microsoft 365 result sends the search terms to Microsoft through your browser, which may keep them in history. The browser handles sign-in. The dock receives no Microsoft 365 credentials or tokens.

Choosing Win as the shortcut enables a keyboard hook to distinguish a standalone Windows key release from shortcuts. It tracks whether another key was used and does not log keystrokes. Switching to another shortcut or Off removes this search hook.

Calculator and unit conversions run locally. Shortcut add-ons are JSON files stored in the Search add-ons folder. Activating a shortcut opens the configured HTTPS destination in your browser with the search terms in the URL. The site receives those terms and the browser may retain the URL in its history.
