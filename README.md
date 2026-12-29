<p align="center">
  <img src="docs/cover.svg" width="100%" alt="ForTube for Windows x64. Watch YouTube. Get ready for Fortnite.">
</p>

<p align="center">
  <a href="https://github.com/Asta7777777/fortube/releases/latest/download/ForTube.exe"><strong>Download ForTube.exe</strong></a>
  &nbsp; · &nbsp;
  <a href="https://github.com/Asta7777777/fortube/releases/latest">Release notes &amp; checksum</a>
  &nbsp; · &nbsp;
  <a href="#memory">Memory</a>
  &nbsp; · &nbsp;
  <a href="#build">Build</a>
</p>

# One click from your feed to the player

Open a video in ForTube and click **Video only**. The current YouTube player fills the window while the app checks whether it can switch to Rust. No links to paste or second sign-in.

| Player label | What happens |
| --- | --- |
| **Rust** | The app decoded a frame and audio from a compatible stream. WebView2 exits before playback transfers to Rust. |
| **YouTube / WebView2** | The site keeps playing in the same window with its own controls. This uses browser memory and avoids losing your video when a direct stream fails. |

**Fullscreen** fills your monitor in either mode. Press **Esc** to restore the previous window. Choose **Full YouTube** to return to the page. A video that requires sign-in or is unavailable on YouTube keeps those requirements.

## Language

ForTube checks your Windows display language at launch. Russian Windows uses Russian. All other languages, including English and Finnish, use English. The app also requests the matching browser interface language. YouTube can use the language set on your account. Changing your keyboard layout has no effect.

## Start here

1. On Windows 10 or 11 x64, exit the old ForTube instance from the tray and replace **ForTube.exe**. Open the new file normally. Keep the same path if you use Windows startup.
2. Use YouTube’s sign-in button. ForTube reuses the 2.1 profile on every launch. The profile lives in `%LOCALAPPDATA%\ForTube\WebProfile`. Google controls session lifetime and [can restrict embedded sign-in](https://support.google.com/accounts/answer/7675428?hl=en).
3. Start a video on YouTube. Click **Video only** above the player. ForTube checks the video ID, current time, pause state and volume before switching. If the check fails, the page stays open.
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

The Rust player probes up to three compatible sources for a few seconds. During this check, WebView2 and the silent probe can briefly use memory together. The app waits for its own browser exit notification and process handles before presenting native video or playing audio. When minimized or on the process tab, the decoder skips converting unseen frames.

The compatibility player keeps the existing WebView2 instance. Its footer shows the combined working sets of ForTube and its browser processes when available. This can be hundreds of megabytes. The app requests the low memory target from WebView2. Choose **Unload** to stop playback and release the browser.

### Compatible videos

The native decoder checks direct MP4 sources up to 720p and 30 fps, including combined streams and separate AAC audio. H.264, VP9 and AV1 support depends on installed Windows codecs. Only URLs supplied by the selected video are used. ForTube does not compute signatures, copy account cookies or passwords, or implement DRM playback.

A small script reads the current playback state and temporarily sizes the existing YouTube player to the window. It restores the page when you return. The site handles streams that require its own player, including live video. Native playback does not sync YouTube watch history. If a native stream fails after switching, the app opens the watch page at the last displayed position.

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

ForTube has no analytics or account server. YouTube, Google and WebView2 make their own network requests. The dedicated WebView2 profile is stored in `%LOCALAPPDATA%\ForTube\WebProfile`. To clear the local session, exit ForTube from the tray and remove that folder. The optional startup switch adds a per-user Windows Run entry pointing to this executable with `--watch`. Turn it off before moving or deleting the file.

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

The executable is unsigned. Run `Get-FileHash .\ForTube.exe -Algorithm SHA256` and compare the result with **SHA256SUMS.txt** from the same release.

<sub>ForTube is an independent utility. YouTube, Google, Fortnite, Epic Games and other names belong to their respective owners.</sub>
