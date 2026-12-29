//! Native, DPI-aware views. Each drawing pass produces the hit map used by
//! the window. No browser, HTML, GPU surface or animation loop for these views.
mod playback;
use crate::{catalog::APPS, engine::*, monitor::wide};
pub use playback::{picture, playback};
#[cfg(test)]
use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*};
const INK: u32 = 0x141521;
const MUTED: u32 = 0x60627a;
const PLUM: u32 = 0x5040d9;
const LIME: u32 = 0xdffe54;
const PAPER: u32 = 0xf9f9f6;
const WHITE: u32 = 0xffffff;
const LINE: u32 = 0xdddde7;
const LILAC: u32 = 0xeeedff;
const DARK: u32 = 0x2a2a3c;
const HOT: u32 = 0xc34013;
const MB: u64 = 1024 * 1024;
pub const BAR: i32 = 106;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Video,
    Tasks,
    Menu,
    Search,
    Home,
    Subs,
    Unload,
    Mode,
    Toggle,
    Rewind,
    Forward,
    Quieter,
    Louder,
    Mute,
    Scrub,
    Expand,
    Back,
    Recent(usize),
    Sort(usize),
    Row(usize),
    All,
    Rescan,
    Skip,
    Stop,
    Install,
    Package,
    Watch,
    Startup,
    Exit,
    Prev,
    Next,
    Pin,
}
pub type Map = Vec<(RECT, Action)>;
#[derive(Default)]
pub struct View {
    pub tasks: bool,
    pub lite: bool,
    pub hint: bool,
    pub transition: bool,
    pub title: String,
    pub duration: u64,
    pub frame: Option<crate::native::Frame>,
    pub volume: u8,
    pub paused: bool,
    pub sound: bool,
    pub ended: bool,
    pub titles: Vec<(String, String)>,
    pub active: bool,
    pub loading: bool,
    pub missing: bool,
    pub scan: bool,
    pub game: bool,
    pub busy: bool,
    pub watching: bool,
    pub pinned: bool,
    pub hover: Option<Action>,
    pub sort: usize,
    pub scroll: usize,
    pub native: u64,
    pub runtime: Option<u64>,
    pub snap: Snapshot,
    pub engine: Engine,
    pub notice: String,
    pub problem: String,
}
pub fn rows(h: i32) -> usize {
    ((h - 293) / 50).max(1) as usize
}
pub fn edit(w: i32, active: bool) -> (i32, i32, i32, i32) {
    if active {
        (72, 69, w - 458, 25)
    } else {
        (55, 223, w - 254, 30)
    }
}
pub fn scale(v: i32, dpi: i32) -> i32 {
    (v * dpi + 48) / 96
}
pub fn logical(v: i32, dpi: i32) -> i32 {
    (v * 96 + dpi / 2) / dpi
}
pub fn rgb(c: u32) -> u32 {
    (c & 0xff) << 16 | (c & 0xff00) | c >> 16
}
fn ram(n: u64) -> String {
    if n >= 1024 * MB {
        format!("{:.2} ГБ", n as f64 / (1024 * MB) as f64).replace('.', ",")
    } else {
        format!("{} МБ", n.div_ceil(MB))
    }
}
// Compare what is actually displayed. Byte-level working set changes
// otherwise invalidate the entire process list every two seconds.
pub fn same_reading(a: u64, b: u64) -> bool {
    if a < 1024 * MB && b < 1024 * MB {
        a.div_ceil(MB) == b.div_ceil(MB)
    } else {
        a == b || ram(a) == ram(b)
    }
}
pub fn same_runtime(a: Option<u64>, b: Option<u64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => same_reading(a, b),
        (None, None) => true,
        _ => false,
    }
}
pub fn meter_rect(width: i32, dpi: i32) -> RECT {
    RECT {
        left: scale(402, dpi),
        top: 0,
        right: scale(logical(width, dpi) - 68, dpi),
        bottom: scale(56, dpi),
    }
}
pub fn paint_meter(dc: HDC, width: i32, dpi: i32, v: &View, dirty: RECT) -> bool {
    let area = meter_rect(width, dpi);
    if dirty.left < area.left || dirty.right > area.right || dirty.bottom > area.bottom {
        return false;
    }
    let c = Canvas {
        d: dc,
        dpi,
        w: logical(width, dpi),
        h: 56,
        v,
        map: vec![],
    };
    c.fill(402, 0, c.w - 470, 56, INK);
    c.meter();
    true
}
fn rate(r: Option<f64>) -> String {
    r.map(|n| format!("{n:.1}%").replace('.', ","))
        .unwrap_or_else(|| "—".into())
}
struct Canvas<'a> {
    d: HDC,
    dpi: i32,
    w: i32,
    h: i32,
    map: Map,
    v: &'a View,
}
impl Canvas<'_> {
    fn s(&self, v: i32) -> i32 {
        scale(v, self.dpi)
    }
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: self.s(x),
            top: self.s(y),
            right: self.s(x + w),
            bottom: self.s(y + h),
        }
    }
    fn fill(&self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        unsafe {
            let b = CreateSolidBrush(rgb(c));
            FillRect(self.d, &self.rect(x, y, w, h), b);
            DeleteObject(b);
        }
    }
    fn poly(&self, p: &[(i32, i32)], c: u32) {
        unsafe {
            let pts = p
                .iter()
                .map(|&(x, y)| POINT {
                    x: self.s(x),
                    y: self.s(y),
                })
                .collect::<Vec<_>>();
            let b = CreateSolidBrush(rgb(c));
            let old = SelectObject(self.d, b);
            let pen = SelectObject(self.d, GetStockObject(NULL_PEN));
            Polygon(self.d, pts.as_ptr(), pts.len() as i32);
            SelectObject(self.d, pen);
            SelectObject(self.d, old);
            DeleteObject(b);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn label(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        s: &str,
        size: i32,
        c: u32,
        weight: i32,
        align: u32,
    ) {
        let mut r = self.rect(x, y, w, h);
        unsafe {
            let f = CreateFontW(
                -self.s(size),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                windows_sys::w!("Segoe UI"),
            );
            let old = SelectObject(self.d, f);
            SetTextColor(self.d, rgb(c));
            SetBkMode(self.d, TRANSPARENT as i32);
            DrawTextW(
                self.d,
                wide(s).as_ptr(),
                -1,
                &mut r,
                DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX | align,
            );
            SelectObject(self.d, old);
            DeleteObject(f);
        }
    }
    fn hit(&mut self, a: Action, x: i32, y: i32, w: i32, h: i32) -> bool {
        self.map.push((self.rect(x, y, w, h), a));
        self.v.hover == Some(a)
    }
    #[allow(clippy::too_many_arguments)]
    fn button(&mut self, a: Action, x: i32, y: i32, w: i32, h: i32, s: &str, bg: u32, c: u32) {
        let hot = self.hit(a, x, y, w, h);
        self.fill(
            x,
            y,
            w,
            h,
            if hot {
                if bg == LIME {
                    0xc3ef19
                } else if c == INK {
                    0xe0dfff
                } else {
                    0x6454f0
                }
            } else {
                bg
            },
        );
        self.label(x, y, w, h, s, 16, c, 650, DT_CENTER);
    }
    fn meter(&self) {
        let (w, v) = (self.w, self.v);
        if v.hint && !v.tasks {
            self.label(
                402,
                0,
                w - 470,
                56,
                "Сначала открой видео на YouTube",
                14,
                LIME,
                600,
                DT_RIGHT,
            );
            return;
        }
        let status = if v.lite && !v.transition {
            "Rust".into()
        } else if v.loading {
            "Запуск…".into()
        } else if v.active {
            v.runtime.map(ram).unwrap_or_else(|| "…".into())
        } else {
            "выгружен".into()
        };
        self.label(
            402,
            0,
            w - 470,
            56,
            &format!("ForTube  {}    /    Плеер  {}", ram(v.native), status),
            14,
            0xd4d3e6,
            500,
            DT_RIGHT,
        );
    }
    fn header(&mut self) {
        use Action::*;
        let (w, v) = (self.w, self.v);
        self.fill(0, 0, w, 56, INK);
        self.poly(
            &[
                (22, 42),
                (31, 13),
                (60, 13),
                (57, 21),
                (38, 21),
                (37, 25),
                (49, 25),
                (47, 32),
                (35, 32),
                (32, 42),
            ],
            LIME,
        );
        self.poly(&[(45, 34), (45, 43), (54, 38)], WHITE);
        self.label(69, 0, 104, 55, "ForTube", 22, WHITE, 750, 0);
        for (x, a, t, on, len) in [
            (182, Video, "Видео", !v.tasks, 92),
            (278, Tasks, "Процессы", v.tasks, 120),
        ] {
            if self.hit(a, x, 0, len, 56) {
                self.fill(x, 0, len, 56, DARK);
            }
            self.label(
                x,
                0,
                len,
                55,
                t,
                16,
                if on { WHITE } else { 0xb6b6c8 },
                650,
                DT_CENTER,
            );
            if on {
                self.fill(x + 13, 52, len - 26, 4, LIME);
            }
        }
        self.meter();
        self.button(Menu, w - 56, 0, 56, 56, "•••", INK, WHITE);
    }
    fn video(&mut self) {
        use Action::*;
        let (w, h, v) = (self.w, self.h, self.v);
        if v.active {
            self.fill(0, 56, w, 50, 0xe9e9ef);
            self.button(Back, 8, 62, 46, 38, "←", PAPER, INK);
            self.fill(60, 62, w - 367, 38, WHITE);
            self.button(Search, w - 377, 62, 70, 38, "Найти", PLUM, WHITE);
            self.button(Mode, w - 300, 62, 154, 38, "Только видео", PAPER, INK);
            self.button(Unload, w - 139, 62, 131, 38, "Выгрузить", INK, WHITE);
            if v.loading || !v.problem.is_empty() {
                self.label(
                    20,
                    BAR + 50,
                    w - 40,
                    60,
                    if v.problem.is_empty() {
                        "Открываю плеер…"
                    } else {
                        &v.problem
                    },
                    20,
                    PLUM,
                    650,
                    DT_CENTER,
                );
            }
            return;
        }
        self.fill(0, 56, w, 219, PLUM);
        for i in 0..4 {
            let x = w - 178 + i * 52;
            self.poly(
                &[(x, 56), (x + 31, 56), (x - 74, 275), (x - 105, 275)],
                0x6353e7,
            );
        }
        self.poly(&[(w - 148, 82), (w - 148, 181), (w - 61, 131)], LIME);
        self.poly(&[(w - 175, 102), (w - 175, 161), (w - 122, 131)], INK);
        self.label(37, 76, w - 220, 72, "Что смотрим?", 46, WHITE, 740, 0);
        self.label(
            40,
            146,
            w - 225,
            34,
            "Вставь ссылку на видео или введи запрос для поиска",
            18,
            WHITE,
            400,
            0,
        );
        self.fill(39, 207, w - 212, 61, WHITE);
        self.button(Search, w - 172, 207, 133, 61, "Найти  →", LIME, INK);
        self.fill(39, 268, w - 78, 7, 0x382bb8);
        if v.missing {
            self.label(
                39,
                296,
                w - 78,
                46,
                "Не удалось открыть WebView2",
                24,
                INK,
                700,
                0,
            );
            self.label(
                39,
                345,
                w - 78,
                38,
                "Установи или восстанови WebView2 Runtime и повтори запуск видео.",
                17,
                MUTED,
                400,
                0,
            );
            self.button(
                Package,
                39,
                400,
                300,
                49,
                "Установить через WinGet",
                PLUM,
                WHITE,
            );
            self.button(Install, 357, 400, 240, 49, "Сайт Microsoft  ↗", PLUM, WHITE);
        } else {
            self.label(
                40,
                289,
                w - 80,
                36,
                if v.problem.is_empty() {
                    "БЫСТРЫЙ ДОСТУП"
                } else {
                    &v.problem
                },
                14,
                if v.problem.is_empty() { MUTED } else { HOT },
                650,
                0,
            );
            for (i, (a, name, desc, c)) in [
                (Home, "Главная YouTube", "Лента и вход в аккаунт", 0xf8314a),
                (Subs, "Подписки", "Новые видео каналов", PLUM),
                (
                    Mode,
                    "Только видео",
                    "Сначала выбери ролик на YouTube",
                    0x007564,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 329 + i as i32 * 62;
                if self.hit(a, 39, y, w - 78, 62) {
                    self.fill(39, y, w - 78, 62, LILAC);
                }
                self.fill(39, y, w - 78, 1, LINE);
                match i {
                    0 => {
                        self.fill(47, y + 20, 34, 23, c);
                        self.poly(&[(60, y + 25), (60, y + 38), (71, y + 31)], WHITE);
                    }
                    1 => {
                        for n in 0..3 {
                            self.fill(47 + n * 4, y + 38 - n * 8, 34 - n * 8, 4, c);
                        }
                    }
                    _ => self.poly(
                        &[
                            (47, y + 34),
                            (65, y + 15),
                            (65, y + 27),
                            (80, y + 27),
                            (59, y + 49),
                            (59, y + 35),
                        ],
                        c,
                    ),
                }
                self.label(101, y, 232, 61, name, 19, INK, 650, 0);
                self.label(338, y, w - 455, 61, desc, 16, MUTED, 400, 0);
                self.label(w - 93, y, 45, 61, "→", 24, PLUM, 600, DT_CENTER);
            }
            self.fill(39, 515, w - 78, 1, LINE);
            let mut y = 535;
            for (i, c) in v.engine.recent.iter().enumerate() {
                if y + 40 > h - 57 {
                    break;
                }
                self.button(
                    Recent(i),
                    39,
                    y,
                    w - 78,
                    39,
                    &format!(
                        "▶    Снова открыть   ·   {}    /    {}:{:02}",
                        v.titles
                            .iter()
                            .find(|(id, _)| id == &c.id)
                            .map(|p| &p.1)
                            .unwrap_or(&c.id),
                        c.start / 60,
                        c.start % 60
                    ),
                    LILAC,
                    INK,
                );
                y += 46;
            }
        }
        self.fill(0, h - 50, w, 50, INK);
        self.fill(34, h - 29, 9, 9, if v.watching { LIME } else { MUTED });
        self.label(
            56,
            h - 50,
            w - 300,
            50,
            if v.watching {
                "Слежу за запуском Fortnite"
            } else {
                "Отслеживание Fortnite выключено"
            },
            15,
            WHITE,
            500,
            0,
        );
        self.button(
            Tasks,
            w - 250,
            h - 50,
            250,
            50,
            "Проверить процессы  →",
            INK,
            LIME,
        );
    }
    fn circle(&self, x: i32, y: i32, r: i32, c: u32) {
        unsafe {
            let b = CreateSolidBrush(rgb(c));
            let old = SelectObject(self.d, b);
            let pen = SelectObject(self.d, GetStockObject(NULL_PEN));
            Ellipse(
                self.d,
                self.s(x - r),
                self.s(y - r),
                self.s(x + r),
                self.s(y + r),
            );
            SelectObject(self.d, pen);
            SelectObject(self.d, old);
            DeleteObject(b);
        }
    }
    fn mark(&self, x: i32, y: i32, id: usize) {
        let (name, _, initial, c) = APPS[id];
        let (cx, cy) = (x + 15, y + 15);
        let dot = |r, c| self.circle(cx, cy, r, c);
        let shape = |pts: &[(i32, i32)], c| {
            self.poly(
                &pts.iter().map(|(i, j)| (x + i, y + j)).collect::<Vec<_>>(),
                c,
            )
        };
        match name {
            "Google Chrome" => {
                dot(15, 0x24ad65);
                shape(
                    &[(3, 6), (9, 1), (15, 0), (22, 2), (28, 8), (15, 9), (9, 17)],
                    0xef4e3e,
                );
                shape(
                    &[
                        (15, 8),
                        (28, 8),
                        (30, 14),
                        (28, 22),
                        (22, 28),
                        (15, 30),
                        (21, 17),
                    ],
                    0xfbbf34,
                );
                dot(8, WHITE);
                dot(6, 0x3480ee);
            }
            "Medal" => {
                dot(15, INK);
                shape(
                    &[
                        (4, 12),
                        (9, 8),
                        (15, 12),
                        (15, 19),
                        (9, 15),
                        (9, 21),
                        (4, 18),
                    ],
                    0xffb235,
                );
                shape(
                    &[
                        (26, 12),
                        (21, 8),
                        (15, 12),
                        (15, 19),
                        (21, 15),
                        (21, 21),
                        (26, 18),
                    ],
                    WHITE,
                );
            }
            "Wallpaper Engine" => {
                dot(15, 0x237ebd);
                self.fill(x + 5, y + 7, 20, 14, WHITE);
                self.fill(x + 7, y + 9, 16, 10, 0x237ebd);
                self.fill(x + 12, y + 22, 6, 2, WHITE);
                self.circle(cx, y + 14, 3, WHITE);
            }
            "Epic Games Launcher" => {
                shape(&[(2, 0), (28, 0), (28, 24), (15, 30), (2, 24)], INK);
                self.label(x + 1, y + 1, 28, 21, "EPIC", 10, WHITE, 730, DT_CENTER);
                self.fill(x + 11, y + 21, 8, 2, WHITE);
            }
            "Discord" => {
                dot(15, 0x5865f2);
                shape(
                    &[
                        (4, 19),
                        (8, 9),
                        (12, 8),
                        (13, 10),
                        (17, 10),
                        (18, 8),
                        (22, 9),
                        (26, 19),
                        (21, 22),
                        (19, 20),
                        (11, 20),
                        (9, 22),
                    ],
                    WHITE,
                );
                self.circle(x + 11, cy, 2, 0x5865f2);
                self.circle(x + 19, cy, 2, 0x5865f2);
            }
            "Spotify" => {
                dot(15, 0x23ce69);
                for j in 0..3 {
                    let t = 9 + 5 * j;
                    shape(
                        &[
                            (6 + j, t),
                            (14, t - 1),
                            (24 - j, t + 2),
                            (23 - j, t + 5),
                            (14, t + 2),
                            (6 + j, t + 3),
                        ],
                        INK,
                    );
                }
            }
            "Scope X" => {
                dot(14, INK);
                dot(11, 0xfe8569);
                self.fill(x, y + 14, 30, 2, INK);
                self.fill(x + 14, y, 2, 30, INK);
                dot(4, WHITE);
            }
            _ => {
                dot(15, c);
                self.label(
                    x,
                    y - 1,
                    30,
                    30,
                    initial,
                    if initial.len() > 1 { 13 } else { 17 },
                    INK,
                    740,
                    DT_CENTER,
                );
            }
        }
    }
    fn check(&self, x: i32, y: i32, on: bool) {
        self.fill(x, y, 19, 19, if on { PLUM } else { 0x9d9fb5 });
        if on {
            self.poly(
                &[
                    (x + 3, y + 10),
                    (x + 5, y + 8),
                    (x + 8, y + 12),
                    (x + 15, y + 4),
                    (x + 17, y + 6),
                    (x + 8, y + 16),
                ],
                WHITE,
            );
        } else {
            self.fill(x + 2, y + 2, 15, 15, PAPER);
        }
    }
    fn review(&mut self) {
        use Action::*;
        let (w, h, v, s) = (self.w, self.h, self.v, &self.v.snap);
        let pct = 100_u64.saturating_sub((s.free * 100).checked_div(s.total).unwrap_or(100));
        self.fill(0, 56, w, 106, PLUM);
        for i in 0..3 {
            let x = w - 368 + i * 40;
            self.poly(
                &[(x, 56), (x + 24, 56), (x - 25, 162), (x - 49, 162)],
                0x6353e7,
            );
        }
        self.label(
            28,
            66,
            w - 320,
            49,
            if v.game {
                "Fortnite запущен"
            } else {
                "Фоновые процессы"
            },
            31,
            WHITE,
            750,
            0,
        );
        self.label(
            30,
            116,
            w - 325,
            30,
            "Выбери, что закрыть перед игрой",
            17,
            WHITE,
            400,
            0,
        );
        self.label(w - 262, 67, 140, 34, "ПАМЯТЬ", 13, WHITE, 700, 0);
        self.label(
            w - 115,
            65,
            84,
            38,
            &if s.total == 0 {
                "—".to_string()
            } else {
                format!("{pct}%")
            },
            26,
            LIME,
            720,
            DT_RIGHT,
        );
        for i in 0..33 {
            self.fill(
                w - 262 + i * 7,
                107,
                5,
                11,
                if i * 100 < (pct as i32) * 33 {
                    LIME
                } else {
                    0x8379e6
                },
            )
        }
        self.label(
            w - 262,
            121,
            240,
            31,
            &if s.total > 0 {
                format!("Доступно {}", ram(s.free))
            } else {
                "Проверка…".into()
            },
            15,
            WHITE,
            500,
            0,
        );
        self.fill(0, 162, w, 41, 0xeeeeef);
        let selected = s.rows.iter().filter(|r| r.selected).count();
        let n = s.rows.len();
        self.hit(All, 14, 162, 43, 41);
        self.check(24, 173, n > 0 && selected == n);
        self.label(
            63,
            162,
            250,
            41,
            &format!("ПРИЛОЖЕНИЕ    /    {n}"),
            13,
            MUTED,
            700,
            0,
        );
        for (i, (x, t)) in [(w - 328, "RAM"), (w - 192, "CPU"), (w - 58, "GPU")]
            .into_iter()
            .enumerate()
        {
            let hot = self.hit(Sort(i), x - 85, 162, 107, 41);
            self.label(
                x - 85,
                162,
                85,
                41,
                t,
                13,
                if hot || v.sort == i { PLUM } else { MUTED },
                710,
                DT_RIGHT,
            );
            if v.sort == i {
                self.fill(x - 44, 200, 64, 3, PLUM);
                self.poly(&[(x + 7, 180), (x + 17, 180), (x + 12, 186)], PLUM);
            }
        }
        let peak = s.rows.iter().map(|r| r.ram).max().unwrap_or(1).max(1);
        let count = rows(h);
        for (j, (i, r)) in s
            .rows
            .iter()
            .enumerate()
            .skip(v.scroll)
            .take(count)
            .enumerate()
        {
            let y = 203 + 50 * j as i32;
            let hot = self.hit(Row(i), 0, y, w - 12, 50);
            if hot || r.selected {
                self.fill(0, y, w - 12, 50, if hot { 0xe3e1ff } else { LILAC });
            }
            self.check(24, y + 15, r.selected);
            let name = APPS[r.group].0;
            self.mark(62, y + 10, r.group);
            self.label(105, y, w - 578, 50, name, 17, INK, 650, 0);
            self.label(
                w - 474,
                y,
                56,
                50,
                &format!("×{}", r.targets.len()),
                14,
                MUTED,
                450,
                0,
            );
            self.label(w - 431, y - 2, 103, 50, &ram(r.ram), 16, INK, 650, DT_RIGHT);
            self.fill(w - 418, y + 38, 90, 3, LINE);
            let len = (r.ram * 90 / peak) as i32;
            self.fill(w - 328 - len, y + 38, len, 3, PLUM);
            for (x, val, min) in [(w - 192, r.cpu, 10.), (w - 58, r.gpu, 20.)] {
                let high = val.unwrap_or(0.) >= min;
                self.label(
                    x - 92,
                    y,
                    92,
                    50,
                    &rate(val),
                    16,
                    if high { HOT } else { INK },
                    if high { 700 } else { 450 },
                    DT_RIGHT,
                );
                if high {
                    self.fill(x + 12, y + 17, 3, 17, 0xff784d);
                }
            }
            self.fill(23, y + 49, w - 50, 1, LINE);
        }
        if n == 0 {
            self.label(
                24,
                208,
                w - 48,
                h - 303,
                if v.scan {
                    "Измеряю нагрузку…"
                } else {
                    "Подходящих фоновых программ нет"
                },
                20,
                MUTED,
                500,
                DT_CENTER,
            );
        }
        if n > count {
            let track = h - 329;
            self.fill(w - 13, 221, 5, track, LINE);
            self.fill(
                w - 13,
                221 + track * v.scroll as i32 / n as i32,
                5,
                (track * count as i32 / n as i32).max(10),
                PLUM,
            );
            self.button(Prev, w - 24, 203, 24, 18, "↑", PAPER, INK);
            self.button(Next, w - 24, h - 108, 24, 18, "↓", PAPER, INK);
        }
        self.fill(0, h - 90, w, 32, 0xeeeeef);
        self.label(
            24,
            h - 90,
            w - 200,
            32,
            if v.scan {
                "Измеряю нагрузку…"
            } else if v.notice.is_empty() {
                "Снимок нагрузки   /   Щёлкни по RAM, CPU или GPU для сортировки"
            } else {
                &v.notice
            },
            14,
            MUTED,
            450,
            0,
        );
        self.button(
            Rescan,
            w - 173,
            h - 90,
            173,
            32,
            "Обновить    F5",
            0xeeeeef,
            PLUM,
        );
        self.fill(0, h - 58, w, 58, INK);
        let sum = s
            .rows
            .iter()
            .filter(|r| r.selected)
            .map(|r| r.ram)
            .sum::<u64>();
        self.label(
            26,
            h - 57,
            w - 365,
            31,
            &format!("Выбрано   {selected}     /     {}", ram(sum)),
            18,
            WHITE,
            700,
            0,
        );
        self.label(
            26,
            h - 30,
            w - 365,
            26,
            "Несохранённые данные могут пропасть",
            14,
            0xc3c3cf,
            400,
            0,
        );
        self.button(Skip, w - 327, h - 51, 137, 44, "Пропустить", INK, WHITE);
        if selected > 0 && !v.scan && !v.busy {
            self.button(Stop, w - 182, h - 51, 160, 44, "Завершить", LIME, INK);
        } else {
            self.fill(w - 182, h - 51, 160, 44, DARK);
            self.label(
                w - 182,
                h - 51,
                160,
                44,
                if v.busy {
                    "Завершаю…"
                } else {
                    "Завершить"
                },
                16,
                0xa9a9ba,
                650,
                DT_CENTER,
            );
        }
    }
}
pub fn draw(dc: HDC, width: i32, height: i32, dpi: i32, v: &View) -> Map {
    let mut c = Canvas {
        d: dc,
        w: logical(width, dpi),
        h: logical(height, dpi),
        dpi,
        map: vec![],
        v,
    };
    c.fill(0, 0, c.w + 1, c.h + 1, PAPER);
    c.header();
    if v.tasks {
        c.review()
    } else {
        c.video()
    }
    c.map
}
pub unsafe fn paint(dc: HDC, width: i32, height: i32, dpi: i32, v: &View) -> Map {
    let h = if v.active && !v.tasks && !v.loading && v.problem.is_empty() {
        scale(BAR, dpi).min(height)
    } else {
        height
    };
    let buf = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, width, h);
    if bmp.is_null() || buf.is_null() {
        if !buf.is_null() {
            DeleteDC(buf);
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        return draw(dc, width, height, dpi, v);
    }
    let old = SelectObject(buf, bmp);
    let map = draw(buf, width, height, dpi, v);
    BitBlt(dc, 0, 0, width, h, buf, 0, 0, SRCCOPY);
    SelectObject(buf, old);
    DeleteObject(bmp);
    DeleteDC(buf);
    map
}
#[cfg(test)]
pub unsafe fn test_video(v: &View) {
    std::fs::create_dir_all("out").unwrap();
    let (w, h, dpi) = (1075, 815, 120);
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biPlanes = 1;
    let dc = CreateCompatibleDC(null_mut());
    let mut ptr = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
    assert!(!ptr.is_null());
    let old = SelectObject(dc, bitmap);
    let mut map = vec![];
    playback(
        dc,
        &mut map,
        v,
        w,
        h,
        dpi,
        false,
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
    );
    assert!(map.iter().any(|e| e.1 == Action::Mode));
    assert!(map.iter().any(|e| e.1 == Action::Expand));
    GdiFlush();
    let data = std::slice::from_raw_parts(ptr.cast::<u8>(), (w * h * 4) as usize);
    let rgb: Vec<_> = data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|x| [x[2], x[1], x[0]])
        .collect();
    let mut writer = png::Encoder::new(
        std::fs::File::create("out/playing.png").unwrap(),
        w as u32,
        h as u32,
    );
    writer.set_color(png::ColorType::Rgb);
    writer
        .write_header()
        .unwrap()
        .write_image_data(&rgb)
        .unwrap();
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn meter_changes_only_when_the_label_changes() {
        for (a, b) in [
            (0, 1),
            (12, MB),
            (MB, MB + 1),
            (1024 * MB - 1, 1024 * MB),
            (1024 * MB, 1025 * MB),
            (1024 * MB, 1030 * MB),
        ] {
            assert_eq!(same_reading(a, b), ram(a) == ram(b));
            assert_eq!(same_runtime(Some(a), Some(b)), ram(a) == ram(b));
        }
        assert!(!same_runtime(None, Some(0)));
        assert!(same_runtime(None, None));
    }
    #[test]
    fn capture_views() {
        unsafe {
            std::fs::create_dir_all("out").unwrap();
            let mut v = View {
                native: 6 * MB,
                watching: true,
                game: true,
                ..Default::default()
            };
            v.snap.total = 15700 * MB;
            v.snap.free = 1434 * MB;
            for (group, n, ram, cpu, gpu, selected) in [
                (0, 19, 1864, 2.1, 1.7, true),
                (1, 9, 565, 1.6, 43.0, true),
                (3, 12, 368, 0.3, 0.0, false),
                (4, 6, 294, 0.7, 1.3, false),
                (5, 4, 167, 1.4, 2.8, false),
                (2, 2, 83, 0.6, 24., true),
                (6, 4, 43, 0.9, 2.8, false),
            ] {
                v.snap.rows.push(Row {
                    group,
                    ram: ram * MB,
                    cpu: Some(cpu),
                    gpu: Some(gpu),
                    selected,
                    targets: vec![
                        Target {
                            pid: 0,
                            group,
                            born: 1
                        };
                        n
                    ],
                });
            }
            let (w, h, dpi) = (1075, 815, 120);
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biPlanes = 1;
            let dc = CreateCompatibleDC(null_mut());
            let mut ptr = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
            assert!(!ptr.is_null());
            let old = SelectObject(dc, bitmap);
            for (tasks, name) in [(false, "start"), (true, "preview")] {
                v.tasks = tasks;
                let map = draw(dc, w, h, dpi, &v);
                assert!(map
                    .iter()
                    .any(|e| e.1 == if tasks { Action::Stop } else { Action::Search }));
                if !tasks {
                    let (x, y, width, height) = edit(logical(w, dpi), false);
                    Canvas {
                        d: dc,
                        dpi,
                        w,
                        h,
                        map: vec![],
                        v: &v,
                    }
                    .label(
                        x,
                        y,
                        width,
                        height,
                        "Ссылка YouTube или запрос",
                        18,
                        MUTED,
                        400,
                        0,
                    );
                }
                GdiFlush();
                let data = std::slice::from_raw_parts(ptr.cast::<u8>(), (w * h * 4) as usize);
                let rgb: Vec<_> = data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|x| [x[2], x[1], x[0]])
                    .collect();
                let mut writer = png::Encoder::new(
                    std::fs::File::create(format!("out/{name}.png")).unwrap(),
                    w as u32,
                    h as u32,
                );
                writer.set_color(png::ColorType::Rgb);
                writer
                    .write_header()
                    .unwrap()
                    .write_image_data(&rgb)
                    .unwrap();
            }
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
        }
    }
}
