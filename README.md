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

# One window for videos and game prep

Paste a YouTube link, open your subscriptions or check which apps are using memory before a match. ForTube watches for Fortnite, shows a list of background apps and waits for your choice. Its start screen, process list and tray watcher run without loading a web renderer.

<table>
<tr>
<td width="50%"><a href="docs/start.png"><img alt="ForTube video tab with search, subscriptions and player mode" src="docs/start.png"></a></td>
<td width="50%"><a href="docs/preview.png"><img alt="ForTube process review with three example selections" src="docs/preview.png"></a></td>
</tr>
<tr>
<td><strong>Video</strong> · Paste a link to go straight to the player.</td>
<td><strong>Processes</strong> · Sort by memory, CPU or GPU usage.</td>
</tr>
</table>

<sub>The Windows UI is in Russian. These previews use sample readings and selections. Real reviews start with every row unchecked.</sub>

## Fullscreen in 2.1

Click the fullscreen button in the YouTube player to fill the **current monitor**. Both the video-only player and the regular YouTube page support it. ForTube hides its toolbar, search box and Windows frame. Use **Esc** or the player button to return to the same window. **F11** toggles the entire player area, even when the site has no fullscreen control.

## Start here

1. Download **ForTube.exe** to a folder you want to keep. Open it normally on Windows 10 or 11 x64.
2. Paste a video link and press **Enter**. A search opens YouTube results. The first tab also has shortcuts to Home and Subscriptions.
3. Choose the **second tab** to review apps at any time. Launching Fortnite while ForTube is running brings up that same tab.
4. Save any work, check the apps you want to stop and click the bright button at the bottom right. Choose **Skip** to leave them all running.

Use **•••** to pin the window, change game detection or opt into Windows startup. Closing the window unloads the player and leaves the watcher in the tray when available. Choose **Exit** in the menu to quit.

### Watching a video

| Mode | What opens |
| --- | --- |
| Video only · default | The official embedded player, without the watch page feed or comments. Direct links support timestamps, Shorts and live video IDs. |
| Full YouTube | The regular watch page, useful for comments, playlists and videos that disallow embedding. Toggle the mode beside the search field. |
| Unloaded | The native start screen. The far-right button beside the mode switch closes the player. Recent links stay in memory until you quit. |

**No installed Chrome or Edge browser required.** Video uses [Microsoft WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). If it is missing, install it with the WinGet button or from Microsoft. Process review still works.

**Account access.** Open YouTube Home and use YouTube's own sign-in button. ForTube needs no API key or developer console setup. Google [can reject embedded sign-in](https://support.google.com/accounts/answer/7675428?hl=en). In that case account-only features are unavailable. ForTube does not import cookies from other browsers, collect passwords or bypass provider checks.

## Memory

Rust and Win32 handle the interface. One on-demand WebView2 controller hosts YouTube and requests the lower memory target when available. Video still needs a Chromium renderer and a decoder.

| Windows check in 2.0 | Observed memory | What was counted |
| --- | ---: | --- |
| Native start screen | 13.7 MiB | Release executable working set four seconds after launch. No browser child process. |
| YouTube Home | 505 MiB | WebView2 processes in the same run, sampled six seconds after startup. |
| Continuous video playback | Unverified | YouTube requested an account check on the hosted runner. |

**The 50–100 MiB target for active playback remains unverified.** If the embedded player requests sign-in, switch to Full YouTube and try the official sign-in button. Some accounts or networks may still be unable to play videos.

<details>
<summary>How these figures were measured</summary>

[This Windows Server 2022 run](https://github.com/Asta7777777/fortube/actions/runs/52354085072) opened the release EXE separately from the video test. The test host used an additional 24–25 MiB. The embedded player loaded a sign-in challenge using 359 MiB of WebView2 memory. That reading covers the challenge page only. The meter uses private working sets when available and falls back to working sets, which can count shared pages more than once. Actual memory use and frame rates vary by video, hardware and runtime version.

</details>

**Compare on your PC.** Play the same video at the same resolution for a minute in each mode. Check both memory counters in the header. Switching tabs keeps the player alive. **Unload** closes it.

## Before a match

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

Use stable Rust for `x86_64-pc-windows-msvc`, Visual Studio Build Tools with the C++ toolchain, and a Windows SDK. The Microsoft linker and resource compiler package the executable. Source code for the application and its tests is Rust.

```powershell
cargo fmt --check
cargo test --locked -- --test-threads=1
cargo build --release --locked
.\target\release\ForTube.exe
```

| Command | Startup behavior |
| --- | --- |
| `ForTube.exe` | Open the video tab without loading WebView2 |
| `ForTube.exe --review` | Open the process list |
| `ForTube.exe --watch` | Start in the tray |

The [Windows workflow](.github/workflows/windows.yml) builds the executable, runs the native tests, captures both panels and checks for browser processes at startup. Each new version with matching release notes ships with a SHA-256 checksum. Verify a download with `Get-FileHash .\ForTube.exe -Algorithm SHA256` and compare it with `SHA256SUMS.txt` from the same release.

<sub>ForTube is an independent utility. YouTube, Google, Fortnite, Epic Games and other names belong to their respective owners.</sub>
