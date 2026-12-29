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

# Browse with your account. Watch in Rust.

Open ForTube and pick a video from your YouTube feed. Click **Video only** to move the current video to the Rust player in the same window. No copying a URL or signing in a second time. ForTube waits for its WebView2 processes to exit before it starts decoding.

| In the app | What you get |
| --- | --- |
| **Full YouTube** | Your feed, search, subscriptions and the official Google sign-in page in a dedicated WebView2 profile. |
| **Video only** | The video fills the window down to a compact playback bar. ForTube uses Windows codecs, a Rust playback loop and a small set of reusable buffers. |
| **Fullscreen** | The entire current monitor. Press **Esc** to restore the previous size and position. |
| **Processes** | A native review of background applications. Launching Fortnite can open this tab automatically. |

> [!IMPORTANT]
> Native playback requires a compatible, directly available MP4 stream. Support varies by video, region, account and YouTube’s current player. If a stream is unavailable, choose **Full YouTube** to return to the site. ForTube never silently starts a second browser to play it.

## Language

ForTube checks your Windows display language at launch. Russian Windows uses Russian. All other languages, including English and Finnish, use English. The app also requests the matching browser interface language. YouTube can use the language set on your account. Changing your keyboard layout has no effect.

## Start here

1. On Windows 10 or 11 x64, exit the old ForTube instance from the tray and replace **ForTube.exe**. Open the new file normally. Keep the same path if you use Windows startup.
2. Use YouTube’s sign-in button. ForTube reuses the 2.1 profile on every launch. The profile lives in `%LOCALAPPDATA%\ForTube\WebProfile`. Google controls session lifetime and [can restrict embedded sign-in](https://support.google.com/accounts/answer/7675428?hl=en).
3. Start a video on YouTube. Click **Video only** above the player. ForTube takes the video ID, time, pause state and volume when available, then closes the web controller. The native player seeks to the nearest whole second when supported.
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

The full YouTube site keeps its own controls. In native mode, click the timeline to seek. Use **•••** or the tray menu for game detection, pinning and startup.

## Memory

The site and the native decoder have separate lifetimes. ForTube listens for the WebView2 browser exit event and checks the process handles it opened for its own profile. Other apps using WebView2 are left alone. While minimized or on the process tab, the decoder skips converting unseen frames. Audio can continue.

### Windows checks

[ForTube 3.1 on Windows x64](https://github.com/Asta7777777/fortube/actions/runs/52511604049) played the same [720p test clip](tests/clock.mp4) from disk and over HTTPS. In each run, the test checked that every observed WebView2 process exited before native playback began. It also toggled fullscreen, sought to eight seconds and confirmed that a local storage marker survived a browser restart.

| Clip source | WebView2 processes closed | Time to playback | Mean working set | Peak working set |
| --- | ---: | ---: | ---: | ---: |
| Local file, English UI | 6 | 2.27 s | 57.8 MiB | 59.1 MiB |
| HTTPS stream, Russian UI | 6 | 1.74 s | 64.8 MiB | 66.1 MiB |

The test selected **Video only** at 2 seconds and timed the switch until a native frame reached 2.2 seconds. Memory samples cover the next three seconds of the ForTube test process on a runner without an audio output device. The full site can use hundreds of megabytes.

The separate live YouTube check reached a sign-in prompt on the hosted runner. ForTube closed its browser and offered to return to the site. We could not verify signed-in playback or measure memory use for an actual YouTube stream.

### Compatible videos

The Rust player accepts directly supplied H.264 MP4 video up to 720p and 30 fps with AAC audio. It can use either a combined file or a separate audio stream. If the current page offers no suitable URL, ForTube can check the public watch page for the same ID without sending account cookies. Signed media URLs stay in memory and go directly to Windows for playback. ForTube does not compute signatures, import cookies, store passwords or implement DRM playback. A short script in the Rust application reads the currently selected video’s playback state and compatible stream descriptions when you switch.

Keep using the full YouTube page for live streams, protected or restricted videos, unsupported codecs, comments, captions and account-specific features. Native playback does not sync YouTube watch history. The search field remains available in site mode.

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
