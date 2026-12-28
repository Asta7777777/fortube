<p align="center">
  <img src="docs/cover.svg" width="100%" alt="ForTube 3 beta. Native video playback and game preparation in one window.">
</p>

<p align="center">
  <a href="https://github.com/Asta7777777/fortube/releases/download/v3.0.0-beta.1/ForTube.exe"><strong>Download ForTube 3 beta for Windows x64</strong></a>
  &nbsp; · &nbsp;
  <a href="https://github.com/Asta7777777/fortube/releases/tag/v3.0.0-beta.1">Release and checksum</a>
  &nbsp; · &nbsp;
  <a href="#memory">Memory</a>
  &nbsp; · &nbsp;
  <a href="#build">Build</a>
</p>

# ForTube 3

A small Windows video player and a process review for Fortnite. Paste a link, search for a public video or open an MP4 file. Switch to the second tab to see what else is using RAM, CPU or GPU time.

**Version 3 has no Chromium, WebView2, Electron, external player or browser fallback.** Rust handles public YouTube requests, track selection, frame timing, NV12 color conversion, seeking, audio buffering and the native interface. Windows Media Foundation reads media and supplies the decoders. You do not need Rust installed to run the EXE.

> [!IMPORTANT]
> **YouTube playback is experimental.** The player can use a public video only when the page supplies a compatible, directly usable stream. A search result does not guarantee playback. Google sign-in, subscriptions, restricted videos, protected streams and live broadcasts are unavailable. ForTube leaves signed URLs unchanged and stops if the site asks for verification. The page format can change.

<table>
<tr>
<td width="50%"><a href="docs/start.png"><img alt="Native search and video controls" src="docs/start.png"></a></td>
<td width="50%"><a href="docs/preview.png"><img alt="A sample process review" src="docs/preview.png"></a></td>
</tr>
<tr>
<td><strong>Video</strong> · Choose a link, file or search query.</td>
<td><strong>Processes</strong> · Review first, then close only selected apps.</td>
</tr>
</table>

<sub>The interface is in Russian. The previews use sample values. All checkboxes start clear in a real review.</sub>

## Start here

1. Exit any older ForTube tray instance. Save **ForTube.exe** from the **v3 beta** release and launch it normally. Use Windows 10 or 11 x64 with Media Foundation and the standard H.264 and AAC codecs.
2. Paste a YouTube watch link, Shorts link, direct HTTPS MP4 URL or search term and press **Enter**. The first row opens a local video. The second shows this session's recent YouTube videos.
3. Choose **Economy** for up to 360p or **Balanced** for up to 720p. These limits apply to YouTube streams with AVC video and AAC audio at up to 30 fps. Switching limits reloads a playing YouTube video near the current position. Local files and direct MP4 links play at their original resolution, up to 1080p.
4. Switch to **Processes** to review apps. Closing the window stops playback and keeps the optional watcher in the tray. Choose **Exit** in the **•••** menu to quit.

| Action | Control |
| --- | --- |
| Pause or resume | Click the video or press Space |
| Jump 10 seconds | Left or right arrow |
| Seek | Click the timeline |
| Volume | Up, down or mouse wheel |
| Mute | M |
| Maximize or restore | F |
| Return to results or home | Esc or the back arrow |
| Refresh process measurements | F5 |

## Memory

A single pending video frame feeds the UI. The narrow audio queue has a limit of 32 PCM blocks. The header shows the current working set and the highest sample observed during this video. On a slow display, a newer frame can replace a pending one.

The [Windows x64 release run](https://github.com/Asta7777777/fortube/actions/runs/52360331683) measured the same 12-second 720p H.264 and AAC pattern from a local file and over HTTPS. Both runs completed with zero browser child processes. The working set includes resident shared pages.

| Source | Mean | Process peak | Samples |
| --- | ---: | ---: | ---: |
| Local MP4 | 45.1 MiB | 47.9 MiB | 59 |
| Direct HTTPS MP4 | 52.4 MiB | 55.0 MiB | 62 |
| YouTube watch page | Unverified | Unverified | Account verification required |

The 50–100 MiB target was met on the direct HTTPS sample. YouTube search returned seven public results, but the test video required verification. **Memory during actual YouTube playback remains unverified.** Longer streams, separate tracks, resolution and hardware can change these numbers.

<details>
<summary>View a decoded test frame</summary>

[![Native ForTube displaying a decoded 720p test frame](docs/playing.png)](docs/playing.png)

The UI test pauses on a decoded color pattern and checks that the top and bottom rows are in the correct order. The screenshot shows the test process on a runner without active audio output. The playback benchmarks above use the release executable.

</details>

<details>
<summary>How to reproduce the benchmark</summary>

Use the [12-second test pattern](tests/clock.mp4) with H.264 video at 1280 × 720, 30 fps, and silent stereo AAC. Save it next to the executable as `clock.mp4` and run `ForTube.exe --measure` with no other ForTube instance open.

The [Windows workflow](.github/workflows/windows.yml) samples the release process working set after the first second, reports the process peak separately and checks for browser children. A passing run requires at least 350 decoded frames, 500 audio packets, 200 paint passes and a frame later than 11 seconds. The check covers decoding and presentation. It does not measure audible sound quality, GPU memory, Fortnite FPS or a prolonged stream.

</details>

## Before a match

- The watcher checks for Fortnite every two seconds. Three detections trigger one review. Six misses reset it. Detection never starts a video or closes an app.
- The [catalog](src/catalog.rs) covers **78 apps and 129 executable names**, including Chrome, Medal, Epic Games Launcher, Discord, Spotify and Wallpaper Engine. Click a heading to sort. A dash means no usable measurement was available.
- Select an app to include its listed processes. The selected RAM total is an estimate. Shared pages, caches and restarted apps affect the actual recovery.
- Only a confirmed selection requests elevation. The helper rechecks owner, session, executable group, PID and start time. A restarted process needs a new review.

> [!WARNING]
> Force-closing apps can lose unsaved work, recordings and downloads. Leave Epic running while it launches or updates the game. ForTube does not change drivers, game files, anti-cheat or clock settings.

## Privacy and removal

Search terms and video IDs go to YouTube. Media requests go to the corresponding media host. ForTube has no analytics service. The recent list lives in memory and expires on exit. Version 3 neither reads nor migrates the old browser profile.

Windows startup is off by default. The tray option creates a per-user Windows Run entry with `--watch`. Disable it before moving or deleting the executable.

## Build

Use stable Rust for `x86_64-pc-windows-msvc`, Visual Studio Build Tools and a Windows SDK. The Microsoft linker and resource compiler package the executable. Application code and tests are written in Rust.

```powershell
cargo fmt --check
cargo test --locked -- --test-threads=1
cargo build --release --locked
.\target\release\ForTube.exe
```

| Command | Startup behavior |
| --- | --- |
| `ForTube.exe` | Open Video |
| `ForTube.exe --review` | Review running applications |
| `ForTube.exe --watch` | Wait in the tray |

The EXE is unsigned. Compare `Get-FileHash .\ForTube.exe -Algorithm SHA256` with `SHA256SUMS.txt` from the same release. The workflow downloads both assets after publication and checks the executable against the tested binary.

<sub>ForTube is an independent utility. YouTube, Google, Fortnite, Epic Games and other names belong to their respective owners.</sub>
