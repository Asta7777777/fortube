#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
#[cfg(windows)]
mod app;
mod catalog;
mod engine;
#[cfg(windows)]
mod fullscreen;
#[cfg(windows)]
mod monitor;
#[cfg(windows)]
mod paint;
#[cfg(windows)]
mod player;

#[cfg(windows)]
fn main() {
    app::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("ForTube is built for Windows x64.")
}
