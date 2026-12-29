use super::*;
impl App {
    pub(super) unsafe fn retire_web(&mut self) {
        if let Some(p) = self.player.take() {
            self.closing = Some(p.close());
            self.v.runtime = None;
        }
    }
    pub(super) unsafe fn reset_video(&mut self) {
        KillTimer(self.hwnd, 3);
        if self.v.lite {
            if let Some(p) = &self.player {
                p.compact(false);
            }
        }
        self.v.lite = false;
        self.v.loading = false;
    }
    pub(super) unsafe fn only_video(&mut self) {
        if self.v.lite {
            self.return_to_site();
            return;
        }
        let Some(p) = &self.player else { return };
        if p.source().and_then(|u| engine::clip(&u)).is_none() {
            self.v.hint = true;
            self.redraw();
            return;
        }
        self.v.hint = false;
        self.v.lite = true;
        p.compact(true);
        p.focus();
        self.layout();
        SetTimer(self.hwnd, 3, 750, None);
    }
    pub(super) unsafe fn return_to_site(&mut self) {
        self.fullscreen(false);
        self.reset_video();
        self.layout();
    }
    pub(super) unsafe fn site_changed(&mut self) {
        if self.v.lite {
            if let Some(p) = &self.player {
                if p.source().and_then(|u| engine::clip(&u)).is_some() {
                    p.compact(true)
                } else {
                    self.return_to_site()
                }
            }
        }
    }
    pub(super) unsafe fn poll_transfer(&mut self) {
        if let Some(closing) = &mut self.closing {
            if !closing.done() && !closing.timed_out() {
                return;
            }
            self.closing = None;
            if !self.next.is_empty() && self.v.active {
                let url = std::mem::take(&mut self.next);
                self.navigate(url);
            }
            self.timers();
        }
    }
}
