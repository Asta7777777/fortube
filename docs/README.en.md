[Русский](../README.md) · [Download ForTube.exe](https://github.com/Asta7777777/fortube/releases/latest/download/ForTube.exe) · [Release history](https://github.com/Asta7777777/fortube/releases)

# ForTube for Windows x64

Keep a dedicated YouTube window while you play Fortnite. The tray app detects the game and shows a review of running apps with RAM, CPU and peak GPU engine usage. The interface is in Russian.

1. Run the EXE normally. The official YouTube page opens in a separate app profile. Sign in with Google on the site.
2. Launch Fortnite. Click the rows you want to close. **Пропустить** skips the review. **Завершить** requests administrator approval and forcibly ends only the selected processes. Save work and clips first.
3. Click the tray icon once for the review, twice to open YouTube. Right-click for subscriptions, optional tray startup, browser setup and exit. Startup is off by default. When enabled, login starts the watcher only.

![Windows preview with sample data](preview.png)

The helper verifies each process identity and excludes the player job, other sessions, other owners, critical processes and unlisted executables. All selections start empty. F5 takes a new sample and clears the selection. GPU percentages can refer to different engines. RAM estimates may include shared pages on older systems.

ForTube can use Chrome, Brave, Edge, Vivaldi or Chromium. With no suitable browser installed it offers a verified local copy of Brave. Browser profiles, sign-in state and optional runtime files live in the ForTube folder under LocalAppData. Google controls sign-in. Playback memory is separate from the tray utility. Neither a fixed RAM budget nor a specific FPS gain is guaranteed.

To remove, disable startup, close the player, exit from the tray, delete the EXE, and optionally delete the ForTube folder under LocalAppData to remove browser data. Releases are unsigned. Compare the SHA-256 digest with the file attached to the same release before running.

For a local build run `.\build.ps1 -Test` with x64 MinGW-w64. See the [build instructions](../README.md#сборка) and [list of supported applications](../src/catalog.hpp).
