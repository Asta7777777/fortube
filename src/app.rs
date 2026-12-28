//! Single top-level window, one EDIT child and an optional video controller.
//! The watcher has no direct path to process termination.
use crate::{
    engine::{self, Snapshot, Target, Watch},
    monitor::{self, wide},
    paint::{self, Action, View},
    player::{self, Command, Event, Player},
    youtube,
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
    current: Option<engine::Clip>,
    volume_before_mute: u8,
    measure: bool,
    rendered: usize,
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
            w!("Ссылка YouTube или запрос") as isize,
        );
        let tray = with_icon(hwnd, icon, NIM_ADD);
        let mut a = App {
            hwnd,
            edit,
            font: null_mut(),
            icon,
            tray,
            restart: RegisterWindowMessageW(w!("TaskbarCreated")),
            dpi: 96,
            width: 0,
            height: 0,
            v: View {
                watching: true,
                volume: 80,
                eco: true,
                native: monitor::my_ram(),
                ..Default::default()
            },
            map: vec![],
            press: None,
            game: Watch::default(),
            scan: None,
            helper: None,
            player: None,
            current: None,
            volume_before_mute: 80,
            measure: false,
            rendered: 0,
        };
        a.layout();
        SetTimer(hwnd, 1, 2000, None);
        a
    }
    fn redraw(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    unsafe fn layout(&mut self) {
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r);
        if r.right <= 0 || r.bottom <= 0 {
            return;
        }
        self.dpi = (GetDpiForWindow(self.hwnd) as i32)
            .max(96)
            .min((r.right * 96 / 754).max(72))
            .min((r.bottom * 96 / 574).max(72));
        self.width = r.right;
        self.height = r.bottom;
        let dpi = self.dpi;
        let active = self.v.active;
        let (x, y, w, h) = paint::edit(paint::logical(self.width, dpi), active);
        let s = |n| paint::scale(n, dpi);
        let font = CreateFontW(
            -s(if active { 16 } else { 18 }),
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
        SendMessageW(self.edit, WM_SETFONT, font as usize, 1);
        if !self.font.is_null() {
            DeleteObject(self.font);
        }
        self.font = font;
        SetWindowPos(
            self.edit,
            HWND_TOP,
            s(x),
            s(y),
            s(w),
            s(h),
            SWP_NOACTIVATE
                | if self.v.tasks {
                    SWP_HIDEWINDOW
                } else {
                    SWP_SHOWWINDOW
                },
        );
        self.scroll(0);
        self.v.hover = None;
        self.press = None;
        self.redraw();
    }
    fn scroll(&mut self, by: i32) {
        if !self.v.tasks && self.v.browse {
            let n = paint::result_rows(paint::logical(self.height, self.dpi));
            self.v.offset = self
                .v
                .offset
                .saturating_add_signed(by as isize)
                .min(self.v.results.len().saturating_sub(n));
            self.redraw();
            return;
        }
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
            (Video, "Видео", !v.tasks),
            (Tasks, "Процессы", v.tasks),
            (Unload, "Выгрузить плеер", false),
            (Pin, "Поверх окон", v.pinned),
            (Watch, "Следить за Fortnite", v.watching),
            (Startup, "Запускать в трее с Windows", startup()),
            (Exit, "Выйти из ForTube", false),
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
        if self.scan.is_some() || self.helper.is_some() || self.player.is_some() {
            SetTimer(
                self.hwnd,
                2,
                if self.scan.is_some() || self.helper.is_some() {
                    110
                } else {
                    350
                },
                None,
            );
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
        self.player = None;
        self.current = None;
        self.v.frame = None;
        self.v.duration = 0;
        self.v.high_water = 0;
        self.v.title.clear();
        self.v.active = false;
        self.v.browse = false;
        self.v.loading = false;
        self.v.paused = false;
        self.v.ended = false;
        self.v.problem.clear();
        self.layout();
        self.timers();
    }
    unsafe fn start(&mut self, input: youtube::Input) {
        self.unload();
        if matches!(
            input,
            youtube::Input::Search(_) | youtube::Input::File(_) | youtube::Input::Https(_)
        ) {
            self.v.results.clear();
            self.v.offset = 0;
        }
        if let youtube::Input::Search(t) = &input {
            self.v.list_title = t.clone();
        }
        self.v.direct_file = matches!(&input, youtube::Input::File(_) | youtube::Input::Https(_));
        self.v.active = true;
        self.v.loading = true;
        self.player = Some(player::start(
            self.hwnd,
            input,
            if self.v.eco { 360 } else { 720 },
            self.v.volume,
        ));
        SetFocus(self.hwnd);
        self.layout();
        self.timers();
    }
    unsafe fn browse(&mut self) {
        self.unload();
        self.v.active = true;
        self.v.browse = true;
        self.layout();
    }
    unsafe fn open_file(&mut self) {
        use std::{ffi::OsString, os::windows::ffi::OsStringExt};
        use windows_sys::Win32::UI::Controls::Dialogs::*;
        let filter = wide("Видео MP4\0*.mp4;*.m4v;*.mov\0\0");
        let mut path = vec![0u16; 32768];
        let mut dlg: OPENFILENAMEW = zeroed();
        dlg.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        dlg.hwndOwner = self.hwnd;
        dlg.lpstrFilter = filter.as_ptr();
        dlg.lpstrFile = path.as_mut_ptr();
        dlg.nMaxFile = path.len() as u32;
        dlg.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;
        if GetOpenFileNameW(&mut dlg) != 0 {
            let end = path.iter().position(|&n| n == 0).unwrap_or(path.len());
            self.start(youtube::Input::File(
                OsString::from_wide(&path[..end]).into(),
            ));
        }
    }
    fn send(&self, c: Command) {
        if let Some(p) = &self.player {
            p.send(c);
        }
    }
    fn seek(&mut self, to: u64) {
        if self.v.duration == 0 || self.v.frame.is_none() {
            return;
        }
        self.v.paused = false;
        self.v.ended = false;
        self.send(Command::Seek(to.min(self.v.duration.saturating_sub(100))));
    }
    unsafe fn poll_media(&mut self) {
        while let Some(event) = self.player.as_ref().and_then(|p| p.rx.try_recv().ok()) {
            match event {
                Event::Results(items) => {
                    self.v.results = items;
                    self.v.offset = 0;
                    self.browse();
                }
                Event::Open {
                    title,
                    item,
                    width,
                    height,
                    duration,
                    sound,
                } => {
                    self.v.title = title;
                    self.v.width = width;
                    self.v.height = height;
                    self.v.duration = duration;
                    self.v.sound = sound;
                    if let Some(item) = item {
                        self.current = Some(item.clip.clone());
                        self.v.recent.retain(|p| p.clip.id != item.clip.id);
                        self.v.recent.insert(0, item);
                        self.v.recent.truncate(24);
                    }
                }
                Event::Failed(reason) => {
                    self.player = None;
                    self.v.frame = None;
                    self.v.problem = reason.into();
                    self.v.loading = false;
                    self.timers();
                    if self.measure {
                        PostQuitMessage(7);
                    }
                }
                Event::End {
                    audio_packets,
                    video_frames,
                } => {
                    self.v.ended = true;
                    self.v.paused = true;
                    if self.measure {
                        let success = audio_packets > 500
                            && video_frames >= 350
                            && self.rendered >= 200
                            && self
                                .v
                                .frame
                                .as_ref()
                                .is_some_and(|f| f.ms > 11000 && f.w == 1280 && f.h == 720);
                        PostQuitMessage(if success { 0 } else { 8 });
                    }
                }
            }
            self.redraw();
        }
        if let Some(frame) = self.player.as_ref().and_then(Player::take) {
            let clock_changed = self
                .v
                .frame
                .as_ref()
                .is_none_or(|f| f.ms / 1000 != frame.ms / 1000);
            self.v.frame = Some(frame);
            self.v.loading = false;
            if clock_changed {
                self.v.native = monitor::my_ram();
                self.v.high_water = self.v.high_water.max(self.v.native);
            }
            if !self.v.tasks && IsWindowVisible(self.hwnd) != 0 && IsIconic(self.hwnd) == 0 {
                if clock_changed {
                    self.redraw()
                } else {
                    InvalidateRect(
                        self.hwnd,
                        &paint::playback_rect(self.width, self.height, self.dpi),
                        0,
                    );
                }
            }
        }
    }
    unsafe fn poll(&mut self) {
        self.poll_media();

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
                    self.v.notice = "Не удалось прочитать процессы".into();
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
                "Не удалось подтвердить список".into()
            } else {
                format!("Завершено процессов   {} из {n}", code - 1)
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
            self.v.notice = "Запрос отменён или нет прав. Ничего не закрыто.".into();
        }
        self.timers();
    }
    unsafe fn show(&mut self, tasks: bool) {
        if self.v.busy {
            return;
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
        SetForegroundWindow(self.hwnd);
        if tasks {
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
            Watch => self.v.watching = !self.v.watching,
            Startup => {
                if !toggle_startup() {
                    MessageBoxW(
                        self.hwnd,
                        w!("Не удалось изменить автозапуск."),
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
                if !self.v.browse && !self.v.results.is_empty() {
                    self.browse()
                } else {
                    self.unload();
                }
            }
            Unload => self.unload(),
            OpenFile => self.open_file(),
            Recent => {
                if self.v.recent.is_empty() {
                    self.v.problem = "Здесь появятся просмотренные видео YouTube".into();
                } else {
                    self.v.results = self.v.recent.clone();
                    self.v.list_title = "Недавние".into();
                    self.v.offset = 0;
                    self.browse();
                }
            }
            Choose(i) => {
                if let Some(r) = self.v.results.get(i) {
                    self.start(youtube::Input::Watch(r.clip.clone()));
                }
            }
            Search => {
                let mut s = [0u16; 2050];
                let n = GetWindowTextW(self.edit, s.as_mut_ptr(), 2050) as usize;
                match youtube::input(&String::from_utf16_lossy(&s[..n])) {
                    Ok(input) => {
                        self.start(input);
                        SetWindowTextW(self.edit, w!(""));
                    }
                    Err(msg) => {
                        if !self.v.active {
                            self.v.problem = msg.into();
                        }
                        SetFocus(self.edit);
                    }
                }
            }
            Mode => {
                self.v.eco = !self.v.eco;
                if self.v.frame.is_some() {
                    if let Some(c) = self.current.clone() {
                        let mut next = c;
                        next.start = self
                            .v
                            .frame
                            .as_ref()
                            .map(|f| (f.ms / 1000) as u32)
                            .unwrap_or_default();
                        self.start(youtube::Input::Watch(next));
                    }
                }
            }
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
                        self.volume_before_mute = self.v.volume;
                        0
                    }
                    Mute => self.volume_before_mute.max(10),
                    Quieter => self.v.volume.saturating_sub(10),
                    _ => (self.v.volume + 10).min(100),
                };
                if !self.v.ended {
                    self.send(Command::Volume(self.v.volume));
                }
            }
            Scrub => {}
            Expand => {
                ShowWindow(
                    self.hwnd,
                    if IsZoomed(self.hwnd) != 0 {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    },
                );
                self.layout();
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
                "Закрытие Epic может прервать загрузку или запуск игры.".into()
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
            player::WAKE => self.poll_media(),
            WM_SIZE => {
                if wp != SIZE_MINIMIZED as usize {
                    self.layout()
                }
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
                    let area = paint::playback_rect(self.width, self.height, self.dpi);
                    let r = ps.rcPaint;
                    let media =
                        !self.v.tasks && self.v.active && !self.v.browse && self.v.frame.is_some();
                    if media {
                        self.rendered += 1;
                    }
                    if media
                        && r.left == area.left
                        && r.right == area.right
                        && r.top == area.top
                        && r.bottom == area.bottom
                    {
                        if let Some(f) = &self.v.frame {
                            paint::frame(dc, area, f)
                        }
                    } else {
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
            WM_MOUSEWHEEL if self.v.tasks || self.v.browse => {
                self.scroll(if (wp >> 16) as i16 > 0 { -2 } else { 2 })
            }
            WM_LBUTTONDOWN => {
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
                    self.v.game = monitor::game();
                    if self.game.tick(self.v.game) {
                        self.show(true);
                    }
                }
                if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
                    let native = monitor::my_ram();
                    if self.v.native.div_ceil(1048576) != native.div_ceil(1048576) {
                        self.v.native = native;
                        if self.v.frame.is_some() {
                            self.v.high_water = self.v.high_water.max(native);
                        }
                        self.redraw();
                    }
                }
            }
            WM_TIMER if wp == 2 => self.poll(),
            WM_CLOSE => self.hide(),
            TRAY => match lp as u32 {
                WM_LBUTTONUP => self.show(false),
                WM_RBUTTONUP => self.action(Action::Menu),
                _ => {}
            },
            OPEN => self.show(wp == 1),
            REFRESH => {
                if self.v.tasks {
                    self.action(Action::Rescan)
                }
            }
            WM_KEYDOWN if !self.v.tasks && self.v.frame.is_some() => match wp as u16 {
                VK_SPACE => self.action(Action::Toggle),
                VK_LEFT => self.action(Action::Rewind),
                VK_RIGHT => self.action(Action::Forward),
                VK_UP => self.action(Action::Louder),
                VK_DOWN => self.action(Action::Quieter),
                VK_ESCAPE => self.action(Action::Back),
                VK_M => self.action(Action::Mute),
                VK_F => self.action(Action::Expand),
                _ => return None,
            },
            WM_KEYDOWN if wp == VK_ESCAPE as usize => {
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
        WM_GETMINMAXINFO => {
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
    let reply = APP.with(|cell| cell.try_borrow_mut().ok()?.as_mut()?.message(msg, wp, lp));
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
        let measure = args.iter().any(|a| a == "--measure");
        let watch = args.iter().any(|s| s == "--watch");
        let tasks = args.iter().any(|s| s == "--review");
        let existing = FindWindowW(wide(monitor::CLASS).as_ptr(), NAME);
        if !existing.is_null() {
            if !watch {
                PostMessageW(existing, OPEN, tasks as usize, 0);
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
            if measure {
                let Some(sample) = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join("clock.mp4")))
                else {
                    std::process::exit(5)
                };
                SendMessageW(hwnd, OPEN, 0, 0);
                APP.with_borrow_mut(|a| {
                    let a = a.as_mut().unwrap();
                    a.measure = true;
                    a.v.watching = false;
                    let source = match std::env::var("FORTUBE_MEASURE_MEDIA") {
                        Ok(url) => match youtube::input(&url) {
                            Ok(input @ youtube::Input::Https(_)) => input,
                            _ => std::process::exit(6),
                        },
                        Err(_) => youtube::Input::File(sample),
                    };
                    a.start(source);
                });
            } else if !watch || !tray {
                PostMessageW(hwnd, OPEN, tasks as usize, 0);
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == WM_KEYDOWN {
                    if msg.hwnd == edit && msg.wParam == VK_RETURN as usize {
                        APP.with_borrow_mut(|a| {
                            if let Some(a) = a {
                                a.action(Action::Search)
                            }
                        });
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
            if measure {
                CoUninitialize();
                std::process::exit(msg.wParam as i32);
            }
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
    unsafe fn wait(until: impl Fn() -> bool) {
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
    #[test]
    fn one_window_lifecycle() {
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
                assert!(a.player.is_none());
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
            SendMessageW(hwnd, OPEN, 0, 0);
            APP.with_borrow_mut(|a| {
                a.as_mut()
                    .unwrap()
                    .start(youtube::Input::File("tests/clock.mp4".into()))
            });
            wait(|| {
                APP.with_borrow(|a| {
                    let a = a.as_ref().unwrap();
                    assert!(a.v.problem.is_empty(), "{}", a.v.problem);
                    a.v.frame.as_ref().is_some_and(|f| f.ms >= 600)
                })
            });
            APP.with_borrow_mut(|a| {
                let a = a.as_mut().unwrap();
                let f = a.v.frame.as_ref().unwrap();
                assert_eq!((f.w, f.h), (1280, 720));
                // Our reference pattern has a black patch at the upper left
                // and a bright moving band in the corresponding lower row.
                let at = |row: usize| {
                    let i = (row * 1280 + 80) * 4;
                    *f.pixels[i..i + 3].iter().max().unwrap()
                };
                println!(
                    "PATTERN upper={} lower={} timestamp={}",
                    at(135),
                    at(585),
                    f.ms
                );
                assert!(at(135) < 30 && at(585) > 180, "vertical orientation failed");
                assert!(a.v.duration > 11000);
                assert!(a.rendered > 1);
                a.action(Action::Toggle);
                assert!(a.v.paused);
                paint::screenshot(&a.v, "playing");
                a.action(Action::Forward);
            });
            wait(|| {
                APP.with_borrow(|a| {
                    a.as_ref()
                        .unwrap()
                        .v
                        .frame
                        .as_ref()
                        .is_some_and(|f| f.ms >= 10500)
                })
            });
            APP.with_borrow_mut(|a| {
                let a = a.as_mut().unwrap();
                a.action(Action::Tasks);
                assert!(a.v.tasks && a.player.is_some());
                a.action(Action::Video);
                a.action(Action::Unload);
                assert!(!a.v.active && a.player.is_none() && a.v.frame.is_none());
            });
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
            APP.replace(None);
            DestroyWindow(hwnd);
            CoUninitialize();
        }
    }
}
