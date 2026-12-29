use super::*;
use crate::{
    native::{self, Command, Event},
    youtube,
};

impl App {
    pub(super) unsafe fn retire_web(&mut self) {
        if let Some(p) = self.player.take() {
            self.closing = Some(p.close());
            self.v.runtime = None;
        }
    }
    pub(super) fn reset_video(&mut self) {
        self.decoder = None;
        self.current = None;
        self.capture = None;
        self.trial = None;
        self.begin = None;
        self.recover = None;
        if self.v.web_video {
            if let Some(p) = &self.player {
                p.compact(false);
            }
        }
        self.v.web_video = false;
        self.v.lite = false;
        self.v.loading = false;
        self.v.transition = false;
        self.v.frame = None;
        self.v.title.clear();
        self.v.duration = 0;
        self.v.ended = false;
        self.v.paused = false;
        self.v.sound = false;
    }

    pub(super) unsafe fn only_video(&mut self) {
        if self.v.lite {
            self.return_to_site();
            return;
        }
        let Some(p) = &self.player else {
            if self.pending.is_none() {
                self.navigate(engine::HOME.into());
            }
            return;
        };
        let Some(c) = p.source().and_then(|url| engine::clip(&url)) else {
            self.v.hint = true;
            self.redraw();
            return;
        };
        self.start_compact(c, true);
    }
    unsafe fn start_compact(&mut self, c: engine::Clip, try_native: bool) {
        let Some(p) = &self.player else { return };
        p.compact(true);
        self.capture = if try_native { p.capture() } else { None };
        self.current = Some(c);
        self.v.hint = false;
        self.v.lite = true;
        self.v.web_video = true;
        self.trial = self.capture.as_ref().map(|_| std::time::Instant::now());
        self.v.loading = self.trial.is_some();
        self.v.problem.clear();
        self.next.clear();
        self.layout();
        self.timers();
        if !self.v.tasks {
            self.player.as_ref().unwrap().focus();
        }
    }
    pub(super) unsafe fn site_changed(&mut self) {
        let Some(url) = self.player.as_ref().and_then(Player::source) else {
            return;
        };
        if url == "about:blank" {
            return;
        }
        let clip = engine::clip(&url);
        if let Some(want) = self.recover.take() {
            if clip.as_ref().is_some_and(|c| c.id == want.id) {
                self.start_compact(want, false);
                return;
            }
        }
        if !self.v.web_video {
            return;
        }
        if let Some(c) = clip {
            if self.current.as_ref().is_none_or(|old| old.id != c.id) {
                self.keep_site();
                self.current = Some(c);
            }
            if let Some(p) = &self.player {
                p.compact(true);
            }
        } else {
            self.return_to_site();
        }
    }
    unsafe fn keep_site(&mut self) {
        self.capture = None;
        self.trial = None;
        self.decoder = None;
        self.begin = None;
        self.v.loading = false;
        self.v.transition = false;
        self.v.problem.clear();
        self.timers();
        self.redraw();
    }
    pub(super) unsafe fn return_to_site(&mut self) {
        if self.v.web_video {
            self.fullscreen(false);
            self.reset_video();
            self.layout();
            self.timers();
            if let Some(p) = &self.player {
                p.focus();
            }
        } else if let Some(c) = self.resume_clip() {
            self.navigate(c.url(false));
        }
    }
    fn resume_clip(&self) -> Option<engine::Clip> {
        let mut c = self.current.clone()?;
        if let Some(f) = &self.v.frame {
            c.start = if self.v.ended {
                0
            } else {
                (f.ms / 1000) as u32
            };
        }
        Some(c)
    }
    // A later stream failure may occur after the old renderer has exited.
    // Reopen the watch page at the last displayed position, without retrying.
    unsafe fn recover_playback(&mut self) {
        if self.v.web_video {
            self.keep_site();
            return;
        }
        if let Some(c) = self.resume_clip() {
            self.navigate(c.url(false));
            self.recover = Some(c);
        }
    }
    unsafe fn probe(&mut self) {
        let Some(data) = self.capture.as_ref().and_then(player::Capture::poll) else {
            return;
        };
        self.capture = None;
        let Some(c) = self.current.clone() else {
            self.keep_site();
            return;
        };
        if self
            .player
            .as_ref()
            .and_then(Player::source)
            .and_then(|u| engine::clip(&u))
            .is_none_or(|x| x.id != c.id)
        {
            self.keep_site();
            return;
        }
        let Ok(input) = youtube::transfer(c, &data, self.v.volume) else {
            self.keep_site();
            return;
        };
        if self.decoder.is_none() {
            let decoder = native::start(self.hwnd, input);
            decoder.visible(!self.v.tasks && IsIconic(self.hwnd) == 0);
            self.decoder = Some(decoder);
            return;
        }
        // This is the second read, after decoding a frame and PCM. A seek,
        // pause or volume change made while checking should survive the switch.
        self.current = Some(input.clip);
        self.v.volume = input.volume;
        self.v.paused = input.paused;
        if input.volume > 0 {
            self.unmute = input.volume;
        }
        self.begin = Some(Command::Begin {
            position: input.position,
            volume: input.volume,
            paused: input.paused,
        });
        self.v.web_video = false;
        self.v.transition = true;
        self.trial = None;
        self.retire_web();
        if !self.v.tasks {
            SetFocus(self.hwnd);
        }
        self.layout();
        self.timers();
    }
    pub(super) unsafe fn poll_transfer(&mut self) {
        if let Some(t) = self.trial {
            if t.elapsed() > std::time::Duration::from_secs(6) {
                self.recover_playback();
                return;
            }
            if self.v.web_video {
                self.probe();
            }
        }
        if let Some(closing) = &mut self.closing {
            let done = closing.done();
            if !done && !closing.timed_out() {
                return;
            }
            self.closing = None;
            self.v.transition = false;
            if let Some(begin) = self.begin.take() {
                if !done {
                    self.recover_playback();
                    return;
                }
                self.trial = Some(std::time::Instant::now());
                self.send(begin);
            }
            self.timers();
            if !self.next.is_empty() && self.v.active && !self.v.lite {
                let url = std::mem::take(&mut self.next);
                self.navigate(url);
            }
            self.redraw();
        }
    }
    pub(super) fn send(&self, c: Command) {
        if let Some(player) = &self.decoder {
            player.send(c)
        }
    }
    pub(super) fn seek(&mut self, to: u64) {
        if self.v.duration == 0 || self.v.frame.is_none() {
            return;
        }
        self.v.paused = false;
        self.v.ended = false;
        self.send(Command::Seek(to.min(self.v.duration.saturating_sub(100))));
    }
    pub(super) unsafe fn media_event(&mut self) {
        while let Some(e) = self.decoder.as_ref().and_then(|p| p.rx.try_recv().ok()) {
            match e {
                Event::Ready {
                    title,
                    duration,
                    sound,
                } => {
                    self.capture = self.player.as_ref().and_then(Player::capture);
                    if self.capture.is_none() {
                        self.recover_playback();
                        return;
                    }
                    self.v.title = title;
                    self.v.duration = duration;
                    self.v.sound = sound;
                }
                Event::Failed(_reason) => {
                    #[cfg(test)]
                    println!("PROBE fallback={_reason:?}");
                    self.recover_playback();
                    return;
                }
                Event::End {
                    audio_packets,
                    video_frames,
                } => {
                    self.v.ended = true;
                    self.v.paused = true;
                    if audio_packets == 0 {
                        self.v.sound = false;
                    }
                    if video_frames == 0 {
                        self.recover_playback();
                        return;
                    }
                }
            }
            self.redraw();
        }
        let Some(player) = self.decoder.as_ref() else {
            return;
        };
        let Some(frame) = player.take() else { return };
        if self.trial.take().is_some() {
            self.v.native = monitor::my_ram();
            self.timers();
        }
        let changed = self
            .v
            .frame
            .as_ref()
            .is_none_or(|f| f.ms / 1000 != frame.ms / 1000);
        let first = self.v.frame.is_none();
        if let Some(old) = self.v.frame.replace(frame) {
            player.recycle(old);
        }
        self.v.loading = false;
        if !self.v.tasks && IsWindowVisible(self.hwnd) != 0 && IsIconic(self.hwnd) == 0 {
            if first || (self.windowed.is_none() && changed) {
                self.redraw();
            } else {
                let area =
                    paint::picture(self.width, self.height, self.dpi, self.windowed.is_some());
                InvalidateRect(self.hwnd, &area, 0);
            }
        }
    }
}
