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

# One click from your feed to the player

Open a video in ForTube and click **Video only**. The app remembers your position and tries a smaller player in the same window. No links to paste. The label tells you which player is running.

| Player | What stays in memory |
| --- | --- |
| **Rust** | The native player and Windows codecs. ForTube waits for its browser processes to exit before starting playback. |
| **WebView2 Lite** | A fresh browser with the official YouTube player, without the feed, comments or recommendations page. |
| **WebView2** | The original watch page when the current player cannot safely transfer, for example during an ad or a live broadcast. |

Click **Fullscreen** to fill the monitor. Press **Esc** to restore the previous window. Choose **Full YouTube** to go back to the site. YouTube’s sign-in and viewing requirements still apply.

## Language

ForTube checks your Windows display language at launch. Russian Windows uses Russian. All other languages, including English and Finnish, use English. The app also requests the matching browser interface language. YouTube can use the language set on your account. Changing your keyboard layout has no effect.

## Start here

1. On Windows 10 or 11 x64, exit the previous copy from the tray. Run **[ForTube-Setup.exe](https://github.com/Asta7777777/fortube/releases/latest/download/ForTube-Setup.exe)** and follow the wizard. Open **ForTube** from Start or the optional desktop shortcut. The default installation is per user and includes the video helper. No manual extraction is needed.
2. Use YouTube’s sign-in button. ForTube reuses the 2.1 profile on every launch. The profile lives in `%LOCALAPPDATA%\ForTube\WebProfile`. Google controls session lifetime and [can restrict embedded sign-in](https://support.google.com/accounts/answer/7675428?hl=en).
3. Start a video on YouTube. Click **Video only** above the player. ForTube checks the video ID, current time, pause state and volume before switching. ForTube tries the native player first when the video can be transferred. If an ad is playing or metadata is still loading, it checks again on the same video. Leaving Video only cancels the retry.
4. Click **Fullscreen** for borderless video. Click **Full YouTube** in the control bar to return to the same watch page at the current position. Closing the window unloads the player and leaves the watcher in the tray when available.

**Requirements.** The site needs [Microsoft WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). If it is missing, ForTube offers WinGet and an official installer link. Chrome and the Edge browser are optional. The native engine uses Windows Media Foundation with H.264 and AAC support.

## Player controls

[![ForTube displaying the 720p test pattern in its native player](docs/playing.png)](docs/playing.png)

<sub>The Windows test machine had no audio output device. On a PC with audio, volume controls appear beside the timestamp.</sub>

| Key | Action |
| --- | --- |
| **Space** | Play or pause |
| **←** and **→** | Seek by ten seconds |
| **↑** and **↓** or mouse wheel | Adjust volume |
| **M** | Mute or restore volume |
| **F** or **F11** | Toggle native fullscreen |
| **Esc** | Leave fullscreen. In the windowed Rust player, return to YouTube. |

These shortcuts apply to the Rust player. YouTube keeps its own controls in compatibility mode. In native mode, click the timeline to seek. Use **•••** or the tray menu for game detection, pinning and startup.

## Memory

**Video only** prioritizes streams close to **360p** for smaller frame buffers. The picture can look softer in fullscreen. ForTube closes the previous browser before starting the native decoder, reuses display buffers and avoids copying a full decoded frame before conversion. Its range reader caches up to **512 KiB per track**. Windows codecs and adaptive streams use additional memory. Minimizing the window or opening the process list releases the spare video buffer while keeping the displayed frame for restore.

On videos that need YouTube’s own player, ForTube tries a standalone embed in a fresh WebView2 session. Browser playback can still use hundreds of megabytes. The footer includes browser working sets when available. Choose **Unload** to stop playback and close the browser. The process watcher stays available.

### Measured on Windows

| Native playback over HTTPS | Mean working set | Highest sample | WebView2 processes still running |
| --- | ---: | ---: | ---: |
| [360p test clip](tests/eco.mp4) | 44.43 MiB | 44.45 MiB | 0 |
| [720p test clip](tests/clock.mp4) | 59.87 MiB | 61.10 MiB | 0 |

The [3.3.1 Windows run](https://github.com/Asta7777777/fortube/actions/runs/52567880034) sampled the release-mode test process for three seconds per clip after all tracked browser processes had exited (six for 360p, seven for 720p). These are short H.264 test patterns with silent AAC on a runner without an audio output device. The readings include shared resident pages and exclude startup, GPU memory and the optional lookup. They do not predict memory use for every YouTube video.

The runner did not confirm playback on the public YouTube watch page. Browser measurements are therefore separate. The loaded watch page and standalone embed showed about 567 MiB and 389 MiB respectively, including ForTube and the browser processes. Neither reading represents verified playback. The app adds its own working set to the private working sets of WebView2 processes where available.

### Compatible videos

The Rust player checks direct MP4 and WebM streams up to 720p and 30 fps, including separate AAC or Opus tracks. WebM requires compatible Windows codecs. It also tries compatible HLS and DASH manifests through Windows media APIs. Support depends on the codecs installed. Native playback does not sync YouTube watch history. If the embed cannot play a video, choose **Full YouTube** to return to the watch page.

The installer and the optional portable ZIP include a copy of [yt-dlp 2026.12.12](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.12). After the page’s sources fail, ForTube can ask it for format metadata for a public video by ID. The helper runs with browser cookies, plugins, external JavaScript runtimes and remote components disabled. It exits before ForTube starts playback. The app checks its SHA-256 digest and accepts only matching, unrestricted video metadata and supported media hosts. Remove **ForTube-tools** to disable this step. The folder includes the upstream binary, source archive, license and third-party notices.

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

Use stable Rust for `x86_64-pc-windows-msvc`, Visual Studio Build Tools with the C++ toolchain, and a Windows SDK. The Microsoft linker and resource compiler package the executable. The Windows application and playback loop are written in Rust.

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

The [Windows workflow](.github/workflows/windows.yml) builds and launches the EXE, checks its startup modes and measures a full switch using a temporary profile. Set `$env:FORTUBE_VIDEO_CHECK = "1"` before `cargo test --release --locked -- --test-threads=1 --nocapture` to include the WebView2 lifecycle tests. The [12-second test pattern](tests/clock.mp4) contains 720p video and silent AAC audio. The tests verify process exit, frame presentation, seeking, both fullscreen modes and profile storage after restarting the browser.

The [installer workflow](.github/workflows/installer.yml) checks the released files, compiles [ForTube.iss](installer/ForTube.iss) with Inno Setup 6 and tests installation, launch, upgrade and removal on Windows. The installer uses Russian on Russian Windows and English otherwise. It adds no background service.

The installer is unsigned. Compare the output of `Get-FileHash .\ForTube-Setup.exe -Algorithm SHA256` with **ForTube-Setup.exe.sha256** on the same release. **SHA256SUMS.txt** covers the optional portable ZIP and standalone EXE. The standalone EXE omits the extra public format lookup.

<sub>ForTube is an independent utility. YouTube, Google, Fortnite, Epic Games and other names belong to their respective owners.</sub>
