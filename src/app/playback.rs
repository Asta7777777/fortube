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
    pub(super) unsafe fn reset_video(&mut self) {
        KillTimer(self.hwnd, 3);
        self.deferred = None;
        self.decoder = None;
        self.current = None;
        self.capture = None;
        self.trial = None;
        self.begin = None;
        self.staged = None;
        if self.v.web_video {
            if let Some(p) = &self.player {
                p.compact(false);
            }
        }
        self.v.web_video = false;
        self.v.embed = false;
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
        let Some(capture) = p.capture() else { return };
        self.capture = Some(capture);
        self.current = Some(c);
        self.v.lite = true;
        self.v.loading = true;
        self.v.transition = true;
        self.v.problem.clear();
        self.v.hint = false;
        self.next.clear();
        self.trial = Some(std::time::Instant::now());
        self.layout();
        self.timers();
    }

    pub(super) unsafe fn site_changed(&mut self) {
        if !self.v.embed {
            return;
        }
        if let Some(url) = self.player.as_ref().and_then(Player::source) {
            if url != "about:blank" && !url.starts_with("https://www.youtube.com/embed/") {
                // An explicit Watch on YouTube action leaves the light player.
                self.fullscreen(false);
                self.reset_video();
                self.layout();
                self.timers();
            }
        }
    }
    pub(super) unsafe fn return_to_site(&mut self) {
        if self.player.is_some() && !self.v.embed {
            self.fullscreen(false);
            self.reset_video();
            self.layout();
            self.timers();
            return;
        }
        if let Some(c) = self.resume_clip() {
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
    // Never reload the watch page implicitly. Use the small, standalone
    // YouTube frame in a new browser after the previous instance has exited.
    unsafe fn recover_playback(&mut self) {
        let Some(c) = self.resume_clip() else { return };
        let paused = self.v.paused && !self.v.ended;
        let mut url = c.url(true);
        if paused {
            url = url.replace("autoplay=1", "autoplay=0");
        }
        url.push_str(&format!("&volume={}", self.v.volume));
        self.navigate(url);
        self.current = Some(c);
        self.v.paused = paused;
    }
    pub(super) unsafe fn frame_started(&mut self) {
        self.v.lite = true;
        self.v.embed = true;
        self.v.web_video = true;
        self.v.transition = false;
        self.v.loading = false;
        self.v.runtime = self.player.as_ref().and_then(Player::ram);
        self.layout();
        if !self.v.tasks {
            if let Some(p) = &self.player {
                p.focus();
            }
        }
    }
    // Keep YouTube in control during ads and initial loading. One timer
    // retries only this user's request and never follows a different clip.
    pub(super) unsafe fn retry_transfer(&mut self) {
        KillTimer(self.hwnd, 3);
        let Some((started, _)) = self.deferred else {
            return;
        };
        if self.capture.is_some() {
            return;
        }
        if started.elapsed().as_secs() >= 180 || !self.v.web_video || self.v.embed {
            self.deferred = None;
            return;
        }
        let Some(player) = self.player.as_ref() else {
            self.deferred = None;
            return;
        };
        let same = player
            .source()
            .and_then(|u| engine::clip(&u))
            .zip(self.current.as_ref())
            .is_some_and(|(a, b)| a.id == b.id);
        if !same {
            self.deferred = None;
            return;
        }
        self.capture = player.capture();
        if self.capture.is_some() {
            self.trial = Some(std::time::Instant::now());
            self.timers();
        } else {
            self.deferred = None;
        }
    }

    unsafe fn capture_current(&mut self) {
        let Some(data) = self.capture.as_ref().and_then(player::Capture::poll) else {
            return;
        };
        self.capture = None;
        self.trial = None;
        let Some(c) = self.current.clone() else {
            return;
        };
        if self
            .player
            .as_ref()
            .and_then(Player::source)
            .and_then(|u| engine::clip(&u))
            .is_none_or(|x| x.id != c.id)
        {
            self.reset_video();
            self.layout();
            self.timers();
            return;
        }
        let prior = self.deferred.take();
        if matches!(data.as_str(), r#""ad""# | r#""loading""#) {
            let (started, misses) = prior.unwrap_or_else(|| (std::time::Instant::now(), 0));
            let misses = if data == r#""ad""# {
                0
            } else {
                misses.saturating_add(1)
            };
            if misses <= 6
                && started.elapsed().as_secs() < 180
                && SetTimer(self.hwnd, 3, 1500, None) != 0
            {
                self.deferred = Some((started, misses));
            }
            if self.v.web_video {
                self.timers();
                return;
            }
        }
        let state = youtube::snapshot(c, &data, self.v.volume);
        match state {
            Ok(input)
                if input.embed || !input.sources.is_empty() || !input.manifests.is_empty() =>
            {
                self.v.web_video = false;
                self.v.loading = true;
                self.v.transition = true;
                self.v.volume = input.volume;
                self.v.paused = input.paused;
                if input.volume > 0 {
                    self.unmute = input.volume;
                }
                self.current = Some(input.clip.clone());
                self.staged = Some(input);
            }
            // Never interrupt an ad, a restricted player or a changed video.
            // These have no transferable stream. Keep controls accessible.
            _ => {
                self.v.web_video = true;
                self.v.loading = false;
                self.v.transition = false;
                if let Some(p) = &self.player {
                    p.compact(true);
                }
                self.layout();
                self.timers();
                return;
            }
        }
        self.retire_web();
        if !self.v.tasks {
            SetFocus(self.hwnd);
        }
        self.layout();
        self.timers();
    }
    pub(super) unsafe fn poll_transfer(&mut self) {
        if self.capture.is_some() {
            self.capture_current();
        }
        if let Some(closing) = &mut self.closing {
            let done = closing.done();
            if !done && !closing.timed_out() {
                return;
            }
            self.closing = None;
            self.v.transition = false;
            if let Some(input) = self.staged.take() {
                if !done {
                    self.recover_playback();
                    return;
                }
                self.begin = Some(Command::Begin {
                    position: input.position,
                    volume: input.volume,
                    paused: input.paused,
                });
                self.trial = Some(std::time::Instant::now());
                let decoder = native::start(self.hwnd, input);
                decoder.visible(!self.v.tasks && IsIconic(self.hwnd) == 0);
                self.decoder = Some(decoder);
            }
            self.timers();
            if !self.next.is_empty() && self.v.active && !self.v.lite {
                let url = std::mem::take(&mut self.next);
                self.navigate(url);
            }
            self.redraw();
        }
        if self.decoder.is_some()
            && self
                .trial
                .is_some_and(|t| t.elapsed() > std::time::Duration::from_secs(16))
        {
            self.recover_playback();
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
                    if let Some(begin) = self.begin.take() {
                        self.send(begin);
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
