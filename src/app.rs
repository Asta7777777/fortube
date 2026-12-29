//! Single top-level window, one EDIT child and an optional video controller.
//! The watcher has no direct path to process termination.
mod playback;
use crate::lang::Text as T;
use crate::{
    engine::{self, Snapshot, Target, Watch},
    fullscreen::{self, Windowed},
    monitor::{self, wide},
    native::{self, Command},
    paint::{self, Action, View},
    player::{self, Player},
};
use std::{
    cell::RefCell,
    hash::{BuildHasher, Hasher, RandomState},
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, TryRecvError},
};
use windows_sys::{
    w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::*, Registry::*},
        UI::{
            Controls::{EM_LIMITTEXT, EM_SETCUEBANNER},
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
};
const TRAY: u32 = WM_APP + 10;
const OPEN: u32 = WM_APP + 11;
const QUIT: u32 = WM_APP + 12;
const REFRESH: u32 = WM_APP + 13;
const RUNKEY: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: *const u16 = w!("ForTube");
thread_local! {
    static APP:RefCell<Option<App>>=const{RefCell::new(None)};
    static APPROVED:RefCell<(isize,Vec<Target>)>=const{RefCell::new((0,vec![]))};
}
fn read_approved(index: usize, ticket: isize) -> isize {
    APPROVED.with_borrow(|(key, plan)| {
        if ticket == 0 || *key != ticket {
            return 0;
        }
        if index == 0 {
            return plan.len() as isize;
        }
        let Some(t) = plan.get((index - 1) / 2) else {
            return 0;
        };
        if index % 2 == 1 {
            ((t.group << 32) | t.pid as usize) as isize
        } else {
            t.born as isize
        }
    })
}
unsafe fn startup() -> bool {
    let mut size = 0;
    RegGetValueW(
        HKEY_CURRENT_USER,
        RUNKEY,
        NAME,
        RRF_RT_REG_SZ,
        null_mut(),
        null_mut(),
        &mut size,
    ) == 0
}
unsafe fn toggle_startup() -> bool {
    if startup() {
        return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUNKEY, NAME) == 0;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let cmd = wide(&format!("\"{}\" --watch", exe.display()));
    RegSetKeyValueW(
        HKEY_CURRENT_USER,
        RUNKEY,
        NAME,
        REG_SZ,
        cmd.as_ptr().cast(),
        (cmd.len() * 2) as u32,
    ) == 0
}
unsafe fn with_icon(hwnd: HWND, icon: HICON, op: u32) -> bool {
    let mut data: NOTIFYICONDATAW = zeroed();
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data.hIcon = icon;
    data.uFlags = NIF_TIP | NIF_ICON | NIF_MESSAGE;
    data.uCallbackMessage = TRAY;
    let tip = wide("ForTube");
    data.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(op, &data) != 0
}
struct App {
    hwnd: HWND,
    edit: HWND,
    font: HFONT,
    font_size: i32,
    windowed: Option<Windowed>,
    icon: HICON,
    tray: bool,
    restart: u32,
    dpi: i32,
    width: i32,
    height: i32,
    v: View,
    map: paint::Map,
    press: Option<Action>,
    game: Watch,
    scan: Option<Receiver<Snapshot>>,
    helper: Option<monitor::Owned>,
    player: Option<Player>,
    pending: Option<Receiver<Player>>,
    next: String,
    decoder: Option<native::Player>,
    capture: Option<player::Capture>,
    closing: Option<player::Closing>,
    current: Option<engine::Clip>,
    deferred: Option<(std::time::Instant, u8)>,
    trial: Option<std::time::Instant>,
    begin: Option<Command>,
    staged: Option<crate::youtube::Playback>,
    unmute: u8,
}
impl App {
    unsafe fn init(hwnd: HWND, icon: HICON) -> Self {
        let edit = CreateWindowExW(
            0,
            w!("EDIT"),
            null(),
            WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            hwnd,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        SendMessageW(edit, EM_LIMITTEXT, 2048, 0);
        SendMessageW(
            edit,
            EM_SETCUEBANNER,
            1,
            wide(T::SearchHint.get()).as_ptr() as isize,
        );
        let tray = with_icon(hwnd, icon, NIM_ADD);
        let mut a = App {
            hwnd,
            edit,
            font: null_mut(),
            font_size: 0,
            windowed: None,
            icon,
            tray,
            restart: RegisterWindowMessageW(w!("TaskbarCreated")),
            dpi: 96,
            width: 0,
            height: 0,
            v: View {
                watching: true,
                volume: 80,
                native: monitor::my_ram(),
                ..Default::default()
            },
            map: vec![],
            press: None,
            game: Watch::default(),
            scan: None,
            helper: None,
            player: None,
            pending: None,
            next: String::new(),
            decoder: None,
            capture: None,
            closing: None,
            current: None,
            deferred: None,
            trial: None,
            begin: None,
            staged: None,
            unmute: 80,
        };
        a.layout();
        a.slow_timer();
        a
    }
    fn redraw(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    unsafe fn fullscreen(&mut self, enter: bool) {
        if enter == self.windowed.is_some() {
            return;
        }
        if enter {
            if self.v.tasks
                || (self.player.is_none() && self.v.frame.is_none())
                || IsWindowVisible(self.hwnd) == 0
            {
                return;
            }
            let Some(frame) = Windowed::enter(self.hwnd) else {
                return;
            };
            self.windowed = Some(frame);
        } else if let Some(frame) = self.windowed.take() {
            if let Some(player) = &self.player {
                player.exit_fullscreen();
            }
            frame.restore(self.hwnd);
        }
        // SetWindowPos sends nested WM_SIZE while APP is already borrowed.
        // Set bounds explicitly so a transition never waits for a resize.
        self.layout();
        self.slow_timer();
        if enter {
            if let Some(player) = &self.player {
                player.focus();
            }
        }
    }
    unsafe fn slow_timer(&self) {
        if self.v.watching
            || (self.windowed.is_none()
                && IsWindowVisible(self.hwnd) != 0
                && IsIconic(self.hwnd) == 0)
        {
            SetTimer(self.hwnd, 1, 2000, None);
        } else {
            KillTimer(self.hwnd, 1);
        }
    }
    unsafe fn layout(&mut self) {
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r);
        if r.right <= 0 || r.bottom <= 0 {
            return;
        }
        if let Some(decoder) = &self.decoder {
            decoder.visible(!self.v.tasks && IsIconic(self.hwnd) == 0);
        }
        self.width = r.right;
        self.height = r.bottom;
        self.press = None;
        self.v.hover = None;
        if self.windowed.is_some() {
            self.map.clear();
            ShowWindow(self.edit, SW_HIDE);
            if let Some(p) = &self.player {
                p.layout(0, self.width, self.height, IsIconic(self.hwnd) == 0);
            }
            self.redraw();
            return;
        }
        self.dpi = (GetDpiForWindow(self.hwnd) as i32)
            .max(96)
            .min((r.right * 96 / 754).max(72))
            .min((r.bottom * 96 / 574).max(72));
        let dpi = self.dpi;
        let active = self.v.active;
        let (x, y, w, h) = paint::edit(paint::logical(self.width, dpi), active);
        let s = |n| paint::scale(n, dpi);
        let size = -s(if active { 16 } else { 18 });
        if self.font_size != size && !self.v.tasks && !self.v.lite {
            let font = CreateFontW(
                size,
                0,
                0,
                0,
                450,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                w!("Segoe UI"),
            );
            if !font.is_null() {
                SendMessageW(self.edit, WM_SETFONT, font as usize, 0);
                if !self.font.is_null() {
                    DeleteObject(self.font);
                }
                self.font = font;
                self.font_size = size;
            }
        }
        SetWindowPos(
            self.edit,
            HWND_TOP,
            s(x),
            s(y),
            s(w),
            s(h),
            SWP_NOACTIVATE
                | if self.v.tasks || self.v.lite {
                    SWP_HIDEWINDOW
                } else {
                    SWP_SHOWWINDOW
                },
        );
        if let Some(p) = &self.player {
            let (top, bottom) = if self.v.web_video {
                (0, r.bottom - s(paint::WEB_BAR))
            } else {
                (s(paint::BAR), r.bottom)
            };
            p.layout(
                top,
                r.right,
                bottom,
                !self.v.tasks && (!self.v.lite || self.v.web_video) && IsIconic(self.hwnd) == 0,
            );
        }
        self.scroll(0);
    }
    fn scroll(&mut self, by: i32) {
        let n = paint::rows(paint::logical(self.height, self.dpi));
        let end = self.v.snap.rows.len().saturating_sub(n);
        self.v.scroll = self.v.scroll.saturating_add_signed(by as isize).min(end);
        self.redraw();
    }
    unsafe fn popup(&self) -> Option<Action> {
        use Action::*;
        let menu = CreatePopupMenu();
        let v = &self.v;
        let entries = [
            (Video, T::Video.get(), !v.tasks),
            (Tasks, T::Processes.get(), v.tasks),
            (Unload, T::UnloadPlayer.get(), false),
            (Pin, T::Pin.get(), v.pinned),
            (Watch, T::Watch.get(), v.watching),
            (Startup, T::Startup.get(), startup()),
            (Exit, T::Exit.get(), false),
        ];
        for (i, (_, label, flag)) in entries.iter().enumerate() {
            if i == 3 || i == 6 {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            AppendMenuW(
                menu,
                MF_STRING | if *flag { MF_CHECKED } else { 0 },
                i + 1,
                wide(label).as_ptr(),
            );
        }
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(self.hwnd);
        let selected = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            self.hwnd,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(self.hwnd, WM_NULL, 0, 0);
        entries.get((selected - 1) as usize).map(|p| p.0)
    }
    unsafe fn timers(&self) {
        if self.scan.is_some()
            || self.helper.is_some()
            || self.pending.is_some()
            || self.closing.is_some()
            || self.trial.is_some()
        {
            SetTimer(self.hwnd, 2, 110, None);
        } else {
            KillTimer(self.hwnd, 2);
        }
    }
    unsafe fn scan(&mut self) {
        if self.scan.is_some() || self.v.busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.scan = Some(rx);
        self.v.scan = true;
        std::thread::spawn(move || {
            let _ = tx.send(monitor::sample());
        });
        self.timers();
        self.redraw();
    }
    unsafe fn unload(&mut self) {
        self.fullscreen(false);
        self.pending = None;
        self.reset_video();
        self.retire_web();
        self.v.hint = false;
        self.next.clear();
        self.v.engine.unload();
        self.v.active = false;
        self.v.loading = false;
        self.v.runtime = None;
        self.v.problem.clear();
        self.v.missing = false;
        self.layout();
        self.timers();
    }
    unsafe fn navigate(&mut self, url: String) {
        if !engine::allowed(&url) {
            return;
        }
        self.fullscreen(false);
        if self.v.lite {
            self.reset_video();
            self.layout();
        }
        self.v.hint = false;
        self.v.problem.clear();
        self.v.missing = false;
        if let Some(p) = &self.player {
            if !p.navigate(&url) {
                self.unload();
                self.v.problem = T::OpenError.get().into();
            }
        } else {
            self.next = url;
            if self.pending.is_none() && self.closing.is_none() {
                self.pending = player::start(self.hwnd);
            }
            self.v.active = self.pending.is_some() || self.closing.is_some();
            self.v.loading = self.v.active;
            self.v.missing = !self.v.active;
            self.layout();
            self.timers();
        }
        self.redraw();
    }
    unsafe fn poll(&mut self) {
        self.poll_transfer();
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(p) => {
                    self.pending = None;
                    self.player = Some(p);
                    self.v.loading = false;
                    self.layout();
                    self.timers();
                    let dest = std::mem::take(&mut self.next);
                    let embed = dest.starts_with("https://www.youtube.com/embed/")
                        && self.current.is_some();
                    self.navigate(dest);
                    if embed && self.player.is_some() {
                        self.frame_started();
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.unload();
                    self.v.missing = true;
                    self.redraw();
                }
                _ => {}
            }
        }
        if let Some(rx) = &self.scan {
            match rx.try_recv() {
                Ok(mut s) => {
                    s.sort(self.v.sort);
                    self.v.snap = s;
                    self.v.scroll = 0;
                    self.v.scan = false;
                    self.scan = None;
                    self.timers();
                    self.redraw();
                }
                Err(TryRecvError::Disconnected) => {
                    self.scan = None;
                    self.v.scan = false;
                    self.v.notice = T::ScanError.get().into();
                    self.timers();
                    self.redraw();
                }
                _ => {}
            }
        }
        if let Some(code) = self.helper.as_ref().and_then(monitor::finished) {
            let n = APPROVED.replace((0, vec![])).1.len();
            self.helper = None;
            self.v.busy = false;
            self.v.notice = if code == 0 || code as usize > n + 1 {
                T::ConfirmError.get().into()
            } else {
                format!("{}   {} {} {n}", T::Stopped.get(), code - 1, T::Of.get())
            };
            self.scan();
        }
    }
    unsafe fn review(&mut self) {
        if !self.v.tasks || self.v.scan || self.v.busy {
            return;
        }
        let plan = self.v.snap.plan();
        if plan.is_empty() || plan.len() > monitor::LIMIT {
            return;
        }
        let ticket = RandomState::new().build_hasher().finish() as isize | 1;
        APPROVED.replace((ticket, plan));
        self.v.busy = true;
        self.helper = monitor::request(self.hwnd, ticket);
        if self.helper.is_none() {
            APPROVED.replace((0, vec![]));
            self.v.busy = false;
            self.v.notice = T::Cancelled.get().into();
        }
        self.timers();
    }
    unsafe fn show(&mut self, tasks: bool) {
        if self.v.busy {
            return;
        }
        if tasks {
            self.fullscreen(false);
        }
        self.v.tasks = tasks;
        if tasks {
            self.v.notice.clear();
            self.scan();
        }
        ShowWindow(
            self.hwnd,
            if IsIconic(self.hwnd) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        self.layout();
        self.slow_timer();
        SetForegroundWindow(self.hwnd);
        if !tasks && self.v.web_video {
            if let Some(p) = &self.player {
                p.focus();
            }
        } else if tasks || self.v.lite {
            SetFocus(self.hwnd);
        } else if !self.v.active {
            SetFocus(self.edit);
        }
    }
    unsafe fn hide(&mut self) {
        if self.v.busy {
            return;
        }
        self.unload();
        self.v.snap = Snapshot::default();
        self.v.tasks = false;
        if self.tray {
            ShowWindow(self.hwnd, SW_HIDE);
            self.slow_timer();
        } else {
            PostMessageW(self.hwnd, QUIT, 0, 0);
        }
    }
    unsafe fn action(&mut self, a: Action) {
        use Action::*;
        if self.v.busy {
            return;
        }
        match a {
            Menu => {
                if let Some(action) = self.popup() {
                    self.action(action)
                }
            }
            Video => self.show(false),
            Tasks => self.show(true),
            Watch => {
                self.v.watching = !self.v.watching;
                self.slow_timer();
            }
            Startup => {
                if !toggle_startup() {
                    MessageBoxW(
                        self.hwnd,
                        wide(T::StartupError.get()).as_ptr(),
                        NAME,
                        MB_ICONWARNING,
                    );
                }
            }
            Pin => {
                self.v.pinned = !self.v.pinned;
                SetWindowPos(
                    self.hwnd,
                    if self.v.pinned {
                        HWND_TOPMOST
                    } else {
                        HWND_NOTOPMOST
                    },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            Exit => {
                PostMessageW(self.hwnd, QUIT, 0, 0);
            }
            Back => {
                if let Some(url) = self.v.engine.previous() {
                    self.navigate(url)
                } else {
                    self.unload()
                }
            }
            Home => self.navigate(engine::HOME.into()),
            Subs => self.navigate(engine::SUBS.into()),
            Recent(i) => {
                if let Some(c) = self.v.engine.recent.get(i) {
                    self.navigate(c.url(false));
                }
            }
            Search => {
                let mut s = [0u16; 2050];
                let len = GetWindowTextW(self.edit, s.as_mut_ptr(), 2050) as usize;
                if let Some(url) = engine::resolve(&String::from_utf16_lossy(&s[..len]), false) {
                    self.navigate(url);
                    SetWindowTextW(self.edit, w!(""));
                    SetFocus(self.hwnd);
                } else {
                    if !self.v.active {
                        self.v.problem = T::InvalidSearch.get().into();
                    }
                    SetFocus(self.edit);
                }
            }
            Mode => self.only_video(),
            Expand => self.fullscreen(self.windowed.is_none()),
            Toggle => {
                if self.v.ended {
                    self.seek(0);
                } else if self.v.frame.is_some() {
                    self.v.paused = !self.v.paused;
                    self.send(Command::Pause(self.v.paused));
                }
            }
            Rewind | Forward => {
                let ms = self.v.frame.as_ref().map(|f| f.ms).unwrap_or_default();
                self.seek(if a == Rewind {
                    ms.saturating_sub(10000)
                } else {
                    ms + 10000
                });
            }
            Mute | Quieter | Louder => {
                self.v.volume = match a {
                    Mute if self.v.volume > 0 => {
                        self.unmute = self.v.volume;
                        0
                    }
                    Mute => self.unmute.max(10),
                    Quieter => self.v.volume.saturating_sub(10),
                    _ => (self.v.volume + 10).min(100),
                };
                if !self.v.ended {
                    self.send(Command::Volume(self.v.volume));
                }
            }
            Scrub => {}
            Unload => self.unload(),
            Package => {
                let winget = std::env::var_os("LOCALAPPDATA")
                    .map(std::path::PathBuf::from)
                    .map(|p| p.join("Microsoft").join("WindowsApps").join("winget.exe"));
                let success = winget.is_some_and(|p| {
                    std::process::Command::new(p)
                        .args([
                            "install",
                            "--id",
                            "Microsoft.EdgeWebView2Runtime",
                            "--exact",
                            "--source",
                            "winget",
                        ])
                        .spawn()
                        .is_ok_and(|mut child| {
                            std::thread::spawn(move || {
                                let _ = child.wait();
                            });
                            true
                        })
                });
                if !success {
                    MessageBoxW(
                        self.hwnd,
                        wide(T::WinGetMissing.get()).as_ptr(),
                        NAME,
                        MB_ICONINFORMATION,
                    );
                }
            }
            Install => {
                let result = ShellExecuteW(
                    self.hwnd,
                    w!("open"),
                    w!("https://developer.microsoft.com/microsoft-edge/webview2/"),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                );
                if (result as isize) <= 32 {
                    MessageBoxW(
                        self.hwnd,
                        wide(T::InstallHelp.get()).as_ptr(),
                        NAME,
                        MB_ICONINFORMATION,
                    );
                }
            }
            All => {
                if !self.v.scan {
                    let on = !self.v.snap.rows.iter().all(|r| r.selected);
                    for r in &mut self.v.snap.rows {
                        r.selected = on;
                    }
                }
            }
            Row(i) => {
                if !self.v.scan {
                    if let Some(r) = self.v.snap.rows.get_mut(i) {
                        r.selected = !r.selected;
                    }
                }
            }
            Sort(i) => {
                self.v.sort = i;
                self.v.snap.sort(i);
                self.v.scroll = 0;
            }
            Rescan => {
                self.v.notice.clear();
                self.scan();
            }
            Prev => self.scroll(-1),
            Next => self.scroll(1),
            Stop => self.review(),
            Skip => {
                if self.v.active || !self.v.game {
                    self.show(false)
                } else {
                    self.hide()
                }
            }
        }
        if matches!(a, All | Row(_)) {
            self.v.notice = if self
                .v
                .snap
                .rows
                .iter()
                .any(|r| r.selected && crate::catalog::APPS[r.group].0 == "Epic Games Launcher")
            {
                T::EpicWarning.get().into()
            } else {
                String::new()
            };
        }
        self.redraw();
    }
    fn at(&self, l: LPARAM) -> Option<Action> {
        let x = l as i16 as i32;
        let y = (l >> 16) as i16 as i32;
        self.map
            .iter()
            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map(|p| p.1)
    }
    unsafe fn message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let hwnd = self.hwnd;
        match msg {
            native::WAKE => self.media_event(),
            WM_SIZE => {
                if !self.v.watching {
                    self.slow_timer();
                }
                if wp == SIZE_MINIMIZED as usize {
                    if let Some(d) = &self.decoder {
                        d.visible(false);
                    }
                    if let Some(p) = &self.player {
                        p.layout(
                            paint::scale(paint::BAR, self.dpi),
                            self.width,
                            self.height,
                            false,
                        )
                    }
                } else {
                    self.layout()
                }
            }
            WM_DPICHANGED | WM_DISPLAYCHANGE if self.windowed.is_some() => {
                if let Some(r) = fullscreen::monitor_bounds(hwnd) {
                    fullscreen::fit(hwnd, r);
                }
                self.layout();
            }
            WM_DPICHANGED => {
                let r = *(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                self.layout();
            }
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                if !dc.is_null() {
                    if self.v.lite && !self.v.tasks {
                        paint::playback(
                            dc,
                            &mut self.map,
                            &self.v,
                            self.width,
                            self.height,
                            self.dpi,
                            self.windowed.is_some(),
                            ps.rcPaint,
                        );
                    } else if self.windowed.is_some() {
                        FillRect(dc, &ps.rcPaint, GetStockObject(BLACK_BRUSH) as HBRUSH);
                    } else if self.map.is_empty()
                        || !paint::paint_meter(dc, self.width, self.dpi, &self.v, ps.rcPaint)
                    {
                        self.map = paint::paint(dc, self.width, self.height, self.dpi, &self.v);
                    }
                }
                EndPaint(hwnd, &ps);
            }
            WM_ERASEBKGND => return Some(1),
            WM_MOUSEMOVE => {
                let hit = self.at(lp);
                if hit != self.v.hover {
                    self.v.hover = hit;
                    self.redraw();
                }
                if hit.is_some() {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                }
            }
            WM_MOUSEWHEEL if !self.v.tasks && self.v.frame.is_some() => {
                self.action(if (wp >> 16) as i16 > 0 {
                    Action::Louder
                } else {
                    Action::Quieter
                })
            }
            WM_MOUSEWHEEL if self.v.tasks => {
                self.scroll(if (wp >> 16) as i16 > 0 { -2 } else { 2 })
            }
            WM_LBUTTONDOWN => {
                if self.v.lite && !self.v.web_video && !self.v.tasks {
                    SetFocus(hwnd);
                }
                self.press = self.at(lp);
            }
            WM_LBUTTONUP => {
                if let Some(action) = self.press.take() {
                    if self.at(lp) == Some(action) {
                        if action == Action::Scrub {
                            let w = (paint::logical(self.width, self.dpi) - 48).max(1);
                            let x = (paint::logical(lp as i16 as i32, self.dpi) - 24).clamp(0, w);
                            self.seek(self.v.duration.saturating_mul(x as u64) / w as u64);
                        } else {
                            self.action(action);
                        }
                    }
                }
            }
            WM_TIMER if wp == 1 => {
                if self.v.watching {
                    let running = monitor::game();
                    if self.v.game != running && self.v.tasks {
                        self.redraw();
                    }
                    self.v.game = running;
                    if self.game.tick(running) {
                        self.show(true);
                    }
                }
                if self.windowed.is_none() && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
                    let native = monitor::my_ram();
                    let runtime = self.player.as_ref().and_then(Player::ram);
                    if !paint::same_reading(self.v.native, native)
                        || !paint::same_runtime(self.v.runtime, runtime)
                    {
                        self.v.native = native;
                        self.v.runtime = runtime;
                        if self.v.lite && !self.v.tasks {
                            let mut bar = paint::picture(self.width, self.height, self.dpi, false);
                            bar.top = bar.bottom;
                            bar.bottom = self.height;
                            InvalidateRect(hwnd, &bar, 0);
                        } else {
                            let meter = paint::meter_rect(self.width, self.dpi);
                            InvalidateRect(hwnd, &meter, 0);
                        }
                    }
                }
            }
            player::SOURCE | player::NAVIGATED => {
                self.site_changed();
                if let Some(url) = self.player.as_ref().and_then(Player::source) {
                    self.v.engine.visit(&url);
                    self.v.hint = false;
                    self.redraw();
                }
            }
            player::TITLE if self.v.web_video => {
                if let Some(t) = self.player.as_ref().and_then(Player::title) {
                    if let Some(sec) = t
                        .strip_prefix("ForTubePosition=")
                        .and_then(|n| n.parse::<u32>().ok())
                        .filter(|n| *n < 86400)
                    {
                        if let Some(c) = self.current.as_mut() {
                            c.start = sec;
                        }
                    }
                }
            }
            player::TITLE => {
                if let (Some(p), Some(c)) = (&self.player, engine::clip(&self.v.engine.current)) {
                    if let Some(title) = p.title() {
                        self.v.titles.retain(|(id, _)| id != &c.id);
                        self.v.titles.insert(0, (c.id, title));
                        self.v.titles.truncate(6);
                    }
                }
            }
            player::SCREEN if !self.v.lite || self.v.web_video => {
                if let Some(p) = &self.player {
                    self.fullscreen(p.fullscreen());
                }
            }
            player::FAILED if self.player.is_some() => {
                self.unload();
                self.v.problem = T::PlayerStopped.get().into();
                self.redraw();
            }
            player::KEY if self.player.is_none() => {}
            player::KEY | WM_KEYDOWN if wp == VK_F11 as usize => {
                if lp & (1 << 30) == 0 {
                    self.fullscreen(self.windowed.is_none());
                }
            }
            player::KEY | WM_KEYDOWN if wp == VK_ESCAPE as usize && self.windowed.is_some() => {
                self.fullscreen(false);
            }
            player::KEY | WM_KEYDOWN
                if wp == VK_ESCAPE as usize && self.v.web_video && !self.v.tasks =>
            {
                self.return_to_site();
            }
            WM_TIMER if wp == 2 => self.poll(),
            WM_TIMER if wp == 3 => self.retry_transfer(),
            WM_CLOSE => self.hide(),
            TRAY => match lp as u32 {
                WM_LBUTTONUP => self.show(false),
                WM_RBUTTONUP => self.action(Action::Menu),
                _ => {}
            },
            OPEN => {
                self.show(wp == 1);
                if wp == 2 && !self.v.active && !self.v.busy {
                    self.navigate(engine::HOME.into());
                }
            }
            REFRESH => {
                if self.v.tasks {
                    self.action(Action::Rescan)
                }
            }
            WM_KEYDOWN if self.v.lite && !self.v.tasks && !self.v.web_video => match wp as u16 {
                VK_SPACE => self.action(Action::Toggle),
                VK_LEFT => self.action(Action::Rewind),
                VK_RIGHT => self.action(Action::Forward),
                VK_UP => self.action(Action::Louder),
                VK_DOWN => self.action(Action::Quieter),
                VK_M => self.action(Action::Mute),
                VK_F if lp & (1 << 30) == 0 => self.action(Action::Expand),
                VK_ESCAPE if lp & (1 << 30) == 0 => self.action(Action::Mode),
                _ => return None,
            },
            WM_KEYDOWN if wp == VK_ESCAPE as usize => {
                if lp & (1 << 30) != 0 {
                    return Some(0);
                }
                if self.v.tasks {
                    self.action(Action::Skip)
                } else {
                    self.hide()
                }
            }
            WM_KEYDOWN if wp == VK_RETURN as usize && !self.v.tasks => self.action(Action::Search),
            n if n == self.restart && n != 0 => {
                self.tray = with_icon(hwnd, self.icon, NIM_ADD);
                if !self.tray {
                    self.show(false);
                }
            }
            _ => return None,
        }
        Some(0)
    }
}
impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            self.pending = None;
            self.player = None;
            with_icon(self.hwnd, self.icon, NIM_DELETE);
            if !self.font.is_null() {
                SendMessageW(self.edit, WM_SETFONT, 0, 0);
                DeleteObject(self.font);
            }
        }
    }
}
unsafe extern "system" fn wnd(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        monitor::REVIEW => return read_approved(wp, lp),
        WM_GETMINMAXINFO if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_POPUP == 0 => {
            let min = &mut *(lp as *mut MINMAXINFO);
            min.ptMinTrackSize = POINT { x: 770, y: 620 };
            return 0;
        }
        QUIT => {
            PostQuitMessage(0);
            return 0;
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    let reply = APP
        .try_with(|cell| cell.try_borrow_mut().ok()?.as_mut()?.message(msg, wp, lp))
        .ok()
        .flatten();
    // Native controls and COM can send synchronous messages while a command runs.
    if reply.is_none() && msg == WM_CLOSE {
        return 0;
    }
    reply.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp))
}
unsafe fn create() -> Option<App> {
    let module = GetModuleHandleW(null());
    let class = wide(monitor::CLASS);
    let icon = LoadIconW(module, std::ptr::without_provenance(1));
    let wc = WNDCLASSW {
        lpfnWndProc: Some(wnd),
        hInstance: module,
        hIcon: icon,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    RegisterClassW(&wc);
    let dpi = GetDpiForSystem() as i32;
    let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
    let mut r = RECT {
        left: 0,
        top: 0,
        right: paint::scale(860, dpi),
        bottom: paint::scale(652, dpi),
    };
    AdjustWindowRectExForDpi(&mut r, style, 0, 0, dpi as u32);
    let work = unsafe {
        let mut rect = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut rect as *mut RECT).cast(), 0);
        rect
    };
    let (x, y) = (work.right - work.left, work.bottom - work.top);
    let (w, h) = (
        (r.right - r.left).min(x - 14).max(770),
        (r.bottom - r.top).min(y - 14).max(620),
    );
    let hwnd = CreateWindowExW(
        0,
        class.as_ptr(),
        NAME,
        style,
        work.left + (x - w) / 2,
        work.top + (y - h) / 2,
        w,
        h,
        null_mut(),
        null_mut(),
        module,
        null(),
    );
    if hwnd.is_null() {
        return None;
    }
    Some(App::init(hwnd, icon))
}
pub fn run() {
    unsafe {
        let args: Vec<_> = std::env::args().skip(1).collect();
        if args.first().is_some_and(|s| s == "--confirmed") {
            let hwnd = args
                .get(1)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0) as HWND;
            let key = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            std::process::exit(monitor::helper(hwnd, key));
        }
        let watch = args.iter().any(|s| s == "--watch");
        let tasks = args.iter().any(|s| s == "--review");
        let existing = FindWindowW(wide(monitor::CLASS).as_ptr(), NAME);
        if !existing.is_null() {
            if !watch {
                PostMessageW(
                    existing,
                    OPEN,
                    if tasks {
                        1
                    } else if watch {
                        0
                    } else {
                        2
                    },
                    0,
                );
            }
            return;
        }
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return;
        }
        if let Some(app) = create() {
            let hwnd = app.hwnd;
            let edit = app.edit;
            let tray = app.tray;
            APP.replace(Some(app));
            if !watch || !tray {
                PostMessageW(
                    hwnd,
                    OPEN,
                    if tasks {
                        1
                    } else if watch {
                        0
                    } else {
                        2
                    },
                    0,
                );
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == WM_KEYDOWN {
                    if msg.hwnd == edit && matches!(msg.wParam as u16, VK_RETURN | VK_F11) {
                        SendMessageW(hwnd, WM_KEYDOWN, msg.wParam, msg.lParam);
                        continue;
                    }
                    if msg.wParam == VK_F5 as usize {
                        PostMessageW(hwnd, REFRESH, 0, 0);
                    }
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            APP.replace(None);
            DestroyWindow(hwnd);
        }
        CoUninitialize();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        thread::sleep,
        time::{Duration, Instant},
    };
    #[track_caller]
    unsafe fn wait(mut until: impl FnMut() -> bool) {
        let start = Instant::now();
        let mut msg = MSG::default();
        while !until() && start.elapsed() < Duration::from_secs(22) {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            sleep(Duration::from_millis(12));
        }
        assert!(until(), "UI transition timeout");
    }
    fn inspect<R>(f: impl FnOnce(&App) -> R) -> R {
        APP.with_borrow(|a| f(a.as_ref().unwrap()))
    }
    unsafe fn frame(hwnd: HWND) -> [i32; 4] {
        let mut r = RECT::default();
        assert_ne!(GetWindowRect(hwnd, &mut r), 0);
        [r.left, r.top, r.right, r.bottom]
    }
    unsafe fn check_fullscreen(hwnd: HWND) {
        let normal = frame(hwnd);
        let before = inspect(|a| a.player.as_ref().unwrap().test_bounds());
        assert!(before[1] > 0);
        let monitor = fullscreen::monitor_bounds(hwnd).unwrap();
        let check = || {
            assert_eq!(
                frame(hwnd),
                [monitor.left, monitor.top, monitor.right, monitor.bottom]
            );
            assert_eq!(
                GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_OVERLAPPEDWINDOW,
                0
            );
            inspect(|a| {
                assert!(a.windowed.is_some() && a.map.is_empty());
                assert_eq!(IsWindowVisible(a.edit), 0);
                assert_eq!(
                    a.player.as_ref().unwrap().test_bounds(),
                    [
                        0,
                        0,
                        monitor.right - monitor.left,
                        monitor.bottom - monitor.top
                    ]
                );
            });
        };
        let restored = || {
            assert_eq!(normal, frame(hwnd));
            inspect(|a| {
                assert!(a.windowed.is_none());
                assert_ne!(IsWindowVisible(a.edit), 0);
                assert_eq!(before, a.player.as_ref().unwrap().test_bounds());
            });
        };
        SendMessageW(hwnd, WM_KEYDOWN, VK_F11 as usize, 0);
        SendMessageW(hwnd, WM_KEYDOWN, VK_F11 as usize, 1 << 30);
        check();
        SendMessageW(hwnd, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        restored();

        ShowWindow(hwnd, SW_MAXIMIZE);
        assert_ne!(IsZoomed(hwnd), 0);
        let max = frame(hwnd);
        SendMessageW(hwnd, player::KEY, VK_F11 as usize, 0);
        check();
        SendMessageW(hwnd, player::KEY, VK_F11 as usize, 0);
        assert_eq!(max, frame(hwnd));
        assert_ne!(IsZoomed(hwnd), 0);
        ShowWindow(hwnd, SW_RESTORE);
        restored();

        SendMessageW(hwnd, player::KEY, VK_F11 as usize, 0);
        check();
        SendMessageW(hwnd, OPEN, 1, 0);
        assert!(inspect(|a| a.windowed.is_none()
            && a.v.tasks
            && a.player.is_some()));
        assert_eq!(normal, frame(hwnd));
        SendMessageW(hwnd, OPEN, 0, 0);
        restored();
        println!("FULLSCREEN f11=ok maximize=ok review=ok");
        inspect(|a| a.player.as_ref().unwrap().test_document());
        wait(|| {
            inspect(|a| a.player.as_ref().unwrap().title().as_deref() == Some("ForTube fixture"))
        });
        for escape in [false, true] {
            println!("FULLSCREEN test request, escape={escape}");
            inspect(|a| a.player.as_ref().unwrap().test_request());
            wait(|| inspect(|a| a.windowed.is_some()));
            // The native event can arrive before the child document has
            // finished entering or exiting. Exercise both ends of the bridge.
            wait(|| {
                inspect(|a| {
                    a.player.as_ref().unwrap().title().as_deref() == Some("ForTube fullscreen")
                })
            });
            assert!(inspect(|a| a.player.as_ref().unwrap().fullscreen()));
            check();
            if escape {
                SendMessageW(hwnd, player::KEY, VK_ESCAPE as usize, 0);
            } else {
                inspect(|a| a.player.as_ref().unwrap().test_leave());
            }
            wait(|| inspect(|a| a.windowed.is_none() && !a.player.as_ref().unwrap().fullscreen()));
            wait(|| {
                inspect(|a| {
                    a.player.as_ref().unwrap().title().as_deref() == Some("ForTube fixture")
                })
            });
            restored();
            println!("FULLSCREEN native and iframe restored escape={escape}");
        }
        println!(
            "FULLSCREEN iframe=ok bounds={}x{} exit=dom+esc",
            monitor.right - monitor.left,
            monitor.bottom - monitor.top
        );
    }
    unsafe fn check_handoff(hwnd: HWND) {
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        let original = frame(hwnd);
        let handles = inspect(|a| a.player.as_ref().unwrap().process_handles());
        assert!(!handles.is_empty());
        let eco = std::env::var_os("FORTUBE_ECO_TEST").is_some();
        let change = |js: &str| {
            let rx = inspect(|a| a.player.as_ref().unwrap().test_query(js));
            let mut done = false;
            wait(|| {
                done |= rx.try_recv().is_ok();
                done
            });
        };
        if eco {
            change("fixture.classList.add('ad-showing')");
        }
        let mark = Instant::now();
        APP.with_borrow_mut(|a| a.as_mut().unwrap().action(Action::Mode));
        if eco {
            wait(|| inspect(|a| a.deferred.is_some() && a.v.web_video));
            assert!(inspect(|a| a.player.is_some() && a.decoder.is_none()));
            change("fixture.classList.remove('ad-showing')");
        }
        wait(|| {
            inspect(|a| {
                assert!(a.v.problem.is_empty(), "{}", a.v.problem);
                if a.decoder.is_some() {
                    assert!(
                        a.decoder.is_some()
                            && a.closing.is_none()
                            && a.player.is_none()
                            && a.pending.is_none()
                    );
                    assert!(handles
                        .iter()
                        .all(|h| WaitForSingleObject(h.0, 0) == WAIT_OBJECT_0));
                }
                a.v.frame.as_ref().is_some_and(|f| f.ms >= 2200)
            })
        });
        println!(
            "HANDOFF stopped_processes={} elapsed_ms={} native_bytes={}",
            handles.len(),
            mark.elapsed().as_millis(),
            monitor::my_ram()
        );
        inspect(|a| {
            assert!(a.v.lite && !a.v.transition && a.v.runtime.is_none());
            assert_eq!(a.current.as_ref().unwrap().start, 2);
            assert_eq!(a.hwnd, hwnd);
            assert_eq!(IsWindowVisible(a.edit), 0);
            let f = a.v.frame.as_ref().unwrap();
            assert!(a.deferred.is_none());
            if eco {
                println!("RETRY transient=resolved same_video=ok");
            }
            assert_eq!((f.w, f.h), if eco { (640, 360) } else { (1280, 720) });
            println!(
                "HANDOFF frame={}x{} web_running={}",
                f.w,
                f.h,
                a.player.is_some()
            );
            assert!(f.ms < 5500 && a.v.duration > 11000);
            assert_eq!(a.v.title, "ForTube   /   720p");
        });
        let mut samples = Vec::new();
        let start = Instant::now();
        wait(|| {
            samples.push(monitor::my_ram());
            start.elapsed() > Duration::from_secs(3)
        });
        println!(
            "HANDOFF working_set samples={} mean_bytes={} high_bytes={}",
            samples.len(),
            samples.iter().sum::<u64>() / samples.len() as u64,
            samples.iter().max().unwrap()
        );
        SendMessageW(hwnd, WM_KEYDOWN, VK_SPACE as usize, 0);
        inspect(|a| {
            assert!(a.v.paused);
            assert!(a.v.frame.as_ref().unwrap().ms >= 4200);
            paint::test_video(&a.v);
        });
        APP.with_borrow_mut(|a| a.as_mut().unwrap().action(Action::Expand));
        let m = fullscreen::monitor_bounds(hwnd).unwrap();
        assert_eq!(frame(hwnd), [m.left, m.top, m.right, m.bottom]);
        assert!(inspect(|a| a.windowed.is_some() && a.player.is_none()));
        SendMessageW(hwnd, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        assert_eq!(frame(hwnd), original);
        SendMessageW(hwnd, OPEN, 1, 0);
        assert!(inspect(|a| a.v.tasks
            && a.decoder.is_some()
            && a.player.is_none()));
        assert_eq!(inspect(|a| a.decoder.as_ref().unwrap().spare_bytes()), 0);
        println!("HIDDEN spare_bytes=0");
        SendMessageW(hwnd, OPEN, 0, 0);
        APP.with_borrow_mut(|a| a.as_mut().unwrap().seek(8000));
        wait(|| inspect(|a| a.v.frame.as_ref().is_some_and(|f| f.ms >= 8000)));
        APP.with_borrow_mut(|a| {
            let a = a.as_mut().unwrap();
            let seconds = a.v.frame.as_ref().unwrap().ms / 1000;
            a.action(Action::Mode);
            assert!(a.decoder.is_none() && !a.v.lite && a.v.frame.is_none());
            assert_eq!(
                a.next,
                format!("https://www.youtube.com/watch?v=ForTube_000&t={seconds}s")
            );
        });
        wait(|| {
            inspect(|a| {
                a.player.as_ref().and_then(Player::title).as_deref() == Some("ForTube fixture")
            })
        });
        let result = inspect(|a| a.player.as_ref().unwrap().test_visits());
        let visits = std::cell::Cell::new(0);
        wait(|| {
            if let Ok(value) = result.try_recv() {
                visits.set(value.parse::<usize>().unwrap());
            }
            visits.get() > 0
        });
        assert_eq!(visits.get(), 2);
        println!("HANDOFF playback=ok fullscreen=ok resume=ok profile_after_browser_restart=ok");
        let query = |script: &str| {
            let rx = inspect(|a| a.player.as_ref().unwrap().test_query(script));
            let mut value = None;
            wait(|| {
                if value.is_none() {
                    value = rx.try_recv().ok();
                }
                value.is_some()
            });
            value.unwrap()
        };
        query("fixture.classList.add('ad-showing')");
        APP.with_borrow_mut(|a| a.as_mut().unwrap().action(Action::Mode));
        wait(|| inspect(|a| a.deferred.is_some() && a.v.web_video));
        SendMessageW(hwnd, player::KEY, VK_ESCAPE as usize, 0);
        query("fixture.classList.remove('ad-showing')");
        SendMessageW(hwnd, WM_TIMER, 3, 0);
        assert!(inspect(|a| a.deferred.is_none()
            && a.player.is_some()
            && !a.v.lite
            && a.capture.is_none()));
        println!("RETRY cancelled=ok");
        for variant in ["restricted", "missing", "unsupported"] {
            let previous = inspect(|a| a.player.as_ref().unwrap().process_handles());
            query(&format!("window.variant='{variant}'"));
            APP.with_borrow_mut(|a| a.as_mut().unwrap().action(Action::Mode));
            wait(|| inspect(|a| !a.v.loading && a.v.web_video && a.player.is_some()));
            inspect(|a| {
                assert!(a.v.lite && a.v.web_video && a.v.problem.is_empty());
                assert!(a.player.is_some() && a.decoder.is_none() && a.closing.is_none());
                let bounds = a.player.as_ref().unwrap().test_bounds();
                assert_eq!(
                    bounds,
                    [
                        0,
                        0,
                        a.width,
                        a.height - paint::scale(paint::WEB_BAR, a.dpi)
                    ]
                );
            });
            if variant == "restricted" {
                assert_eq!(query("fixture.hasAttribute('data-ft-player') && fixture.querySelector('video')===window.originalVideo && Number(localStorage.testVisits)===2"),"true");
                let from = query("window.originalVideo.currentTime")
                    .parse::<f64>()
                    .unwrap();
                let start = Instant::now();
                wait(|| start.elapsed() > Duration::from_millis(450));
                assert!(
                    query("window.originalVideo.currentTime")
                        .parse::<f64>()
                        .unwrap()
                        > from
                );
            } else {
                wait(|| {
                    inspect(|a| {
                        a.v.embed
                            && a.player.as_ref().and_then(Player::title).as_deref()
                                == Some("ForTube light fixture")
                    })
                });
                assert!(previous
                    .iter()
                    .all(|h| WaitForSingleObject(h.0, 0) == WAIT_OBJECT_0));
                assert_eq!(query("document.querySelectorAll('iframe').length===1 && !window.originalVideo && location.search.includes('start=2')"),"true");
                println!(
                    "FALLBACK {variant} old_processes_exited={} frame_only=ok",
                    previous.len()
                );
            }
            APP.with_borrow_mut(|a| a.as_mut().unwrap().action(Action::Expand));
            assert_eq!(frame(hwnd), [m.left, m.top, m.right, m.bottom]);
            SendMessageW(hwnd, player::KEY, VK_ESCAPE as usize, 0);
            assert!(inspect(|a| a.v.web_video && a.windowed.is_none()));
            SendMessageW(hwnd, player::KEY, VK_ESCAPE as usize, 0);
            assert!(inspect(|a| !a.v.lite && a.player.is_some()));
            wait(|| {
                inspect(|a| {
                    a.player.as_ref().and_then(Player::title).as_deref() == Some("ForTube fixture")
                })
            });
            assert_eq!(query("!document.querySelector('[data-ft-player],[data-ft-window],[data-ft-parent]') && window.originalVideo.isConnected"),"true");
            println!("FALLBACK {variant} same_profile=ok fullscreen=ok");
        }
    }
    #[test]
    fn one_window_lifecycle() {
        let lang_id = if std::env::var_os("FORTUBE_CLOCK_COMMIT").is_some() {
            0x0419
        } else {
            0x040b
        };
        crate::lang::set_for_test(crate::lang::Language::from_id(lang_id));
        println!("UI_LANGUAGE {}", crate::lang::current().tag());
        unsafe {
            assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0);
            let app = create().unwrap();
            let hwnd = app.hwnd;
            assert!(!app.edit.is_null());
            APP.replace(Some(app));
            SendMessageW(hwnd, OPEN, 0, 0);
            wait(|| APP.with_borrow(|a| !a.as_ref().unwrap().map.is_empty()));
            APP.with_borrow(|a| {
                let a = a.as_ref().unwrap();
                assert!(a.player.is_none() && a.pending.is_none());
                println!("NATIVE_START bytes={}", monitor::my_ram());
            });
            SendMessageW(hwnd, OPEN, 1, 0);
            wait(|| APP.with_borrow(|a| !a.as_ref().unwrap().v.scan));
            APP.with_borrow(|a| {
                let a = a.as_ref().unwrap();
                assert!(a.v.tasks && a.v.snap.plan().is_empty());
                assert_eq!(a.hwnd, hwnd);
            });
            assert_eq!(read_approved(0, 1234), 0);
            assert!(APPROVED.with_borrow(|a| a.1.is_empty()));
            if std::env::var_os("FORTUBE_VIDEO_CHECK").is_some() {
                SendMessageW(hwnd, OPEN, 0, 0);
                APP.with_borrow_mut(|a| a.as_mut().unwrap().navigate(engine::HOME.into()));
                wait(|| APP.with_borrow(|a| !a.as_ref().unwrap().v.loading));
                APP.with_borrow(|a| {
                    assert!(
                        a.as_ref().unwrap().player.is_some(),
                        "WebView2 controller could not start"
                    )
                });
                wait(|| APP.with_borrow(|a| a.as_ref().unwrap().v.runtime.is_some()));
                let loaded = Instant::now();
                wait(|| loaded.elapsed() > Duration::from_secs(6));
                APP.with_borrow_mut(|a| {
                    let a = a.as_mut().unwrap();
                    println!(
                        "HOME_VIEW native={} player={:?} youtube_origin={}",
                        monitor::my_ram(),
                        a.player.as_ref().unwrap().ram(),
                        a.v.engine.current.starts_with(engine::HOME)
                    );
                    a.action(Action::Tasks);
                    assert!(a.v.tasks && a.player.is_some());
                    a.action(Action::Video);
                });
                check_fullscreen(hwnd);
                check_handoff(hwnd);
                APP.with_borrow_mut(|a| {
                    let a = a.as_mut().unwrap();
                    a.action(Action::Unload);
                    assert!(a.windowed.is_none());
                    assert!(!a.v.active && a.player.is_none() && a.pending.is_none());
                });
            }
            if let Some(link) = std::env::var("FORTUBE_VIDEO_LINK")
                .ok()
                .filter(|s| !s.is_empty())
            {
                let closed = Instant::now();
                wait(|| closed.elapsed() > Duration::from_secs(5));
                println!("AFTER_UNLOAD bytes={}", monitor::my_ram());
                let dest = engine::resolve(&link, false).expect("Invalid test URL");
                let wanted = engine::clip(&dest).unwrap();
                APP.with_borrow_mut(|a| a.as_mut().unwrap().navigate(dest.clone()));
                wait(|| APP.with_borrow(|a| !a.as_ref().unwrap().v.loading));
                let start = Instant::now();
                wait(|| start.elapsed() > Duration::from_secs(9));
                let frame =
                    APP.with_borrow(|a| a.as_ref().unwrap().player.as_ref().unwrap().test_frame());
                let captured = std::cell::Cell::new(false);
                wait(|| {
                    if let Ok(ok) = frame.try_recv() {
                        captured.set(ok);
                        return true;
                    }
                    captured.get()
                });
                assert!(captured.get());
                APP.with_borrow_mut(|a| {
                    let a = a.as_mut().unwrap();
                    let p = a.player.as_ref().unwrap();
                    println!(
                        "YT_WATCH native={} player={:?} has_audio={} has_title={}",
                        monitor::my_ram(),
                        p.ram(),
                        p.audio(),
                        p.title().is_some()
                    );
                    if p.source()
                        .and_then(|u| engine::clip(&u))
                        .is_some_and(|c| c.id == wanted.id)
                    {
                        a.action(Action::Mode);
                    }
                });
                let start = Instant::now();
                wait(|| {
                    inspect(|a| {
                        !a.v.lite
                            || (a.v.web_video
                                && !a.v.loading
                                && start.elapsed() > Duration::from_secs(2))
                            || !a.v.problem.is_empty()
                            || a.v.frame.as_ref().is_some_and(|f| f.ms > 3000)
                            || start.elapsed() > Duration::from_secs(17)
                    })
                });
                if inspect(|a| a.v.web_video) {
                    let shot = inspect(|a| a.player.as_ref().unwrap().test_frame());
                    let mut done = false;
                    wait(|| {
                        done |= shot.try_recv().unwrap_or(false);
                        done
                    });
                }
                APP.with_borrow_mut(|a| {
                    let a = a.as_mut().unwrap();
                    assert!(a.v.problem.is_empty());
                    println!(
                        "YT_HANDOFF selected={} web_alive={} position_ms={:?} error={}",
                        a.v.lite,
                        a.player.is_some(),
                        a.v.frame.as_ref().map(|f| f.ms),
                        a.v.problem
                    );
                    a.action(Action::Unload);
                    assert!(a.player.is_none() && a.decoder.is_none() && !a.v.active);
                });
                // Measure the independent official embed on the same runner.
                // This reports page memory even if YouTube requests sign-in.
                wait(|| inspect(|a| a.closing.is_none()));
                APP.with_borrow_mut(|a| {
                    let a = a.as_mut().unwrap();
                    a.navigate(wanted.url(true));
                    a.current = Some(wanted.clone());
                });
                wait(|| inspect(|a| a.v.embed && a.player.is_some()));
                let clock = Instant::now();
                wait(|| clock.elapsed() > Duration::from_secs(8));
                inspect(|a| {
                    let p = a.player.as_ref().unwrap();
                    println!(
                        "EMBED_VIEW native={} player={:?} has_audio={} frame_only={}",
                        monitor::my_ram(),
                        p.ram(),
                        p.audio(),
                        p.source()
                            .is_some_and(|s| s.starts_with("https://www.youtube.com/embed/"))
                    );
                });
                APP.with_borrow_mut(|a| a.as_mut().unwrap().action(Action::Unload));
            }
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
            APP.replace(None);
            DestroyWindow(hwnd);
            CoUninitialize();
        }
    }
}
