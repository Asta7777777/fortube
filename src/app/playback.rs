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
        self.staged = None;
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
        self.capture = p.capture();
        self.current = Some(c);
        self.v.hint = false;
        self.v.lite = true;
        self.v.loading = true;
        self.v.transition = true;
        self.v.problem.clear();
        self.next.clear();
        self.fullscreen(false);
        SetFocus(self.hwnd);
        self.layout();
        self.timers();
        self.poll_transfer();
    }

    pub(super) unsafe fn return_to_site(&mut self) {
        let Some(mut c) = self.current.clone() else {
            return;
        };
        if let Some(f) = &self.v.frame {
            c.start = if self.v.ended {
                0
            } else {
                (f.ms / 1000) as u32
            };
        }
        self.navigate(c.url(false));
    }

    // Only the user action above can create a staged request. Monitor the
    // old browser asynchronously, with zero decoding until it has exited.
    pub(super) unsafe fn poll_transfer(&mut self) {
        if self.v.transition && self.staged.is_none() {
            let data = match &self.capture {
                Some(c) => match c.poll() {
                    Some(d) => d,
                    None => return,
                },
                None => String::new(),
            };
            self.capture = None;
            let Some(c) = self.current.clone() else {
                return;
            };
            let request = youtube::transfer(c, &data, self.v.volume);
            if let Ok(p) = &request {
                self.current = Some(p.clip.clone());
            }
            self.staged = Some(request);
            self.retire_web();
            self.timers();
        }
        if let Some(closing) = &mut self.closing {
            let done = closing.done();
            if !done && !closing.timed_out() {
                return;
            }
            self.closing = None;
            self.timers();
            if !done && self.staged.is_some() {
                self.staged = Some(Err("WebView2 не завершился. Плеер не запущен."));
            }
            if !self.next.is_empty() && self.v.active && !self.v.lite {
                let url = std::mem::take(&mut self.next);
                self.navigate(url);
                return;
            }
        }
        let Some(request) = self.staged.take() else {
            return;
        };
        self.v.transition = false;
        self.timers();
        debug_assert!(self.player.is_none() && self.pending.is_none() && self.closing.is_none());
        match request {
            Ok(p) => {
                self.v.volume = p.volume;
                self.v.paused = p.paused;
                if self.v.volume > 0 {
                    self.unmute = self.v.volume;
                }
                let decoder = native::start(self.hwnd, p);
                decoder.visible(!self.v.tasks && IsIconic(self.hwnd) == 0);
                self.decoder = Some(decoder);
            }
            Err(reason) => {
                self.v.loading = false;
                self.v.problem = reason.into();
            }
        }
        self.redraw();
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
                Event::Open {
                    title,
                    duration,
                    sound,
                } => {
                    self.v.title = title;
                    self.v.duration = duration;
                    self.v.sound = sound;
                }
                Event::Failed(reason) => {
                    self.fullscreen(false);
                    self.decoder = None;
                    self.v.frame = None;
                    self.v.loading = false;
                    self.v.problem = reason.into();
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
                        self.v.problem = "Нет кадров для воспроизведения.".into();
                    }
                }
            }
            self.redraw();
        }
        let Some(player) = self.decoder.as_ref() else {
            return;
        };
        let Some(frame) = player.take() else { return };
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
