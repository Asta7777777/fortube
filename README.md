<p align="center">
  <img src="docs/cover.svg" width="100%" alt="ForTube for Windows x64. Watch YouTube. Get ready for Fortnite.">
</p>

<p align="center">
  <a href="https://github.com/Asta7777777/fortube/releases/latest/download/ForTube-Setup.exe"><strong>Install ForTube for Windows x64</strong></a>
  &nbsp; · &nbsp;
  <a href="https://github.com/Asta7777777/fortube/releases/latest">Release notes &amp; checksum</a>
  &nbsp; · &nbsp;
  <a href="#memory">Memory</a>
  &nbsp; · &nbsp;
  <a href="#build">Build</a>
</p>

# Keep the video playing

**Video only** expands the YouTube player you are already using. There is no reload, URL lookup, custom decoder or forced resolution. Keep YouTube’s controls for quality, captions, speed, volume, live streams and playlists. Choose **Full YouTube** to bring back the rest of the page.

## Language

ForTube checks your Windows display language at launch. Russian Windows uses Russian. All other languages, including English and Finnish, use English. The app also requests the matching browser interface language. YouTube can use the language set on your account. Changing your keyboard layout has no effect.

## Start here

1. On Windows 10 or 11 x64, exit the previous copy from the tray. Run **[ForTube-Setup.exe](https://github.com/Asta7777777/fortube/releases/latest/download/ForTube-Setup.exe)** and follow the wizard. Open **ForTube** from Start or the optional desktop shortcut. The installer sets up ForTube for your Windows account.
2. Use YouTube’s sign-in button. ForTube reuses the 2.1 profile on every launch. The profile lives in `%LOCALAPPDATA%\ForTube\WebProfile`. Google controls session lifetime and [can restrict embedded sign-in](https://support.google.com/accounts/answer/7675428?hl=en).
3. Start a video and click **Video only**. Use **Fullscreen** or **F11** to hide both app bars. **Esc** exits fullscreen. Press it again to return to the full page.
4. Choose **Unload** to stop playback and release the browser. Closing the window also unloads the player and leaves the watcher in the tray when available.

**Requirements** · [Microsoft WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) hosts YouTube. ForTube offers WinGet and an official installer link if the runtime is missing. Chrome and the Edge browser are optional.

## Memory

ForTube asks WebView2 to use its low memory target. In **Video only** it hides the comments and recommendations, detaches image sources in those sections and requests a one-time cache cleanup after the layout settles. **Full YouTube** restores the images that YouTube has not replaced. The video element stays connected throughout. YouTube can still adapt quality automatically if you have selected Auto.

The footer includes ForTube’s working set and the private working sets of WebView2 processes where available. Savings vary with the page, video buffers and Windows memory pressure. The 3.3 native player benchmarks do not apply to this version.

## Automatic updates

Starting with 3.4, installed copies running without administrator privileges check this repository’s latest stable release on startup and every six hours. ForTube downloads **ForTube-Setup.exe** in the background only when a higher version is available. It checks the expected release URL, size and SHA-256 digest returned by GitHub. Preview releases and invalid downloads are ignored.

A ready update installs after closing the window or exiting the app. If ForTube is already in the tray it can update there and return to the tray. No separate updater service runs. Exit the old copy and run Setup once to upgrade from 3.3.1 or earlier.

<details>
<summary>See the unloaded player and shortcuts</summary>

[![English shortcuts view after unloading YouTube](docs/start.png)](docs/start.png)

Choose **Unload** to release the player and keep the process watcher. Choose **YouTube Home** to reopen your feed.

</details>

## Before a match

[![ForTube process review with example selections](docs/preview.png)](docs/preview.png)

This preview uses sample values. A real review starts with all applications unchecked.

- ForTube checks for Fortnite every two seconds. Three detections trigger a single review. Six misses reset the watcher. Detection never starts playback or stops apps.
- The [catalog](src/catalog.rs) groups **129 executable names into 78 applications**, including Medal, Chrome, Epic Games Launcher, Wallpaper Engine, Discord and Spotify. Each snapshot samples CPU and GPU activity. Click a column heading to sort, scroll for more, or press **F5** for a fresh snapshot and selection.
- An em dash means a counter was unavailable. GPU usage is the busiest reported GPU engine for the app. The selected memory total is an estimate. Shared pages, caches and apps that restart can change the amount actually recovered.
- Only a confirmed selection requests administrator access. The helper rechecks owner, session, group, PID and start time. Restarted processes require another review.

> [!WARNING]
> Force-closing an app can lose unsaved work, recordings, downloads and browser sessions. Leave the Epic launcher running while it is launching or updating the game. ForTube does not modify Fortnite, anti-cheat, drivers or GPU clock settings.

<details>
<summary><strong>Profile, privacy and removal</strong></summary>

To uninstall, exit ForTube from the tray and remove it from **Windows Settings → Apps → Installed apps**. Your local YouTube sign-in profile is kept for reinstalls. ForTube has no analytics or account server. YouTube, Google and WebView2 make their own network requests. The dedicated WebView2 profile is stored in `%LOCALAPPDATA%\ForTube\WebProfile`. To clear the local session, exit ForTube from the tray and remove that folder. The optional startup switch adds a per-user Windows Run entry pointing to this executable with `--watch`. Turn it off before moving or deleting the file.

</details>

## Build

Use stable Rust for `x86_64-pc-windows-msvc`, Visual Studio Build Tools with the C++ toolchain, and a Windows SDK. The Microsoft linker and resource compiler package the executable. The application is written in Rust. YouTube handles video playback.

```powershell
cargo fmt --check
cargo test --locked -- --test-threads=1
cargo build --release --locked
.\target\release\ForTube.exe
```

| Command | Startup behavior |
| --- | --- |
| `ForTube.exe` | Open YouTube Home in the saved profile |
| `ForTube.exe --review` | Open the process list |
| `ForTube.exe --watch` | Start in the tray |

The [Windows workflow](.github/workflows/windows.yml) tests the same playing video across three mode switches, checks that hidden images are released and restored, and runs fullscreen and update validation tests. It compiles [ForTube.iss](installer/ForTube.iss) with Inno Setup 6 and tests installation, launch, upgrade and removal before publishing.

The installer is unsigned. Compare the output of `Get-FileHash .\ForTube-Setup.exe -Algorithm SHA256` with **ForTube-Setup.exe.sha256** on the same release.

<sub>ForTube is an independent utility. YouTube, Google, Fortnite, Epic Games and other names belong to their respective owners.</sub>
