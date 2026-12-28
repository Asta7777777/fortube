![ForTube](docs/cover.svg)

# ForTube for Windows

ForTube combines a lightweight native start screen, an on-demand YouTube player and a process review in one window. The application is written in Rust. WebView2 renders the official YouTube player when needed.

**Version 2 is in Windows testing.** The previous release was retired.

- Open a video link to skip the recommendation feed and comments.
- Choose **Processes** to review app groups by memory, CPU or GPU usage.
- ForTube detects Fortnite and offers a review. All rows start unchecked.
- Only a selection you confirm can be force-closed. Save your work first.

## Build

On Windows x64, install stable Rust with MSVC, Visual Studio C++ Build Tools, a Windows SDK and Microsoft WebView2 Runtime. Run `cargo test --locked` and `cargo build --locked --release`. The output is `target/release/ForTube.exe`.
