#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
#[cfg(windows)]
mod app;
mod catalog;
mod engine;
#[cfg(windows)]
mod fullscreen;
mod lang;
#[cfg(windows)]
mod monitor;
#[cfg(windows)]
mod paint;
#[cfg(windows)]
mod player;
#[cfg(windows)]
mod update;

#[cfg(windows)]
fn main() {
    app::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("ForTube is built for Windows x64.")
}
