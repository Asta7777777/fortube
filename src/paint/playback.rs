use super::*;
pub const WEB_BAR: i32 = 42;
const FOOTER: i32 = 82;
pub fn picture(w: i32, h: i32, dpi: i32, full: bool) -> RECT {
    RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: if full { h } else { h - scale(FOOTER, dpi) },
    }
}
impl Canvas<'_> {
    fn web_controls(&mut self) {
        use Action::*;
        let (w, h, v) = (self.w, self.h, self.v);
        let y = h - WEB_BAR;
        self.fill(0, y - 1, w + 1, WEB_BAR + 2, INK);
        self.label(16, y, 98, WEB_BAR, "YouTube", 16, WHITE, 650, 0);
        let status = if v.loading {
            T::CheckingStream.get().to_owned()
        } else if let Some(web) = v.runtime {
            format!(
                "{}   /   {}",
                if v.embed {
                    T::LiteWeb.get()
                } else {
                    "WebView2"
                },
                ram(web.saturating_add(v.native))
            )
        } else {
            "WebView2".into()
        };
        self.label(116, y, w - 460, WEB_BAR, &status, 14, 0xbfbad9, 550, 0);
        self.button(Menu, w - 337, y, 49, WEB_BAR, "•••", INK, WHITE);
        self.button(
            Mode,
            w - 288,
            y,
            138,
            WEB_BAR,
            T::FullSite.get(),
            DARK,
            WHITE,
        );
        self.button(
            Expand,
            w - 150,
            y,
            150,
            WEB_BAR,
            T::Fullscreen.get(),
            INK,
            LIME,
        );
    }
    fn controls(&mut self) {
        use Action::*;
        let (w, h, v) = (self.w, self.h, self.v);
        let y = h - 41;
        let f = v.frame.as_ref().unwrap();
        self.hit(Toggle, 0, 0, w, h - FOOTER);
        self.fill(0, h - FOOTER - 1, w + 1, FOOTER + 3, INK);
        self.label(22, h - FOOTER, w - 293, 29, &v.title, 14, WHITE, 600, 0);
        self.label(
            w - 261,
            h - FOOTER,
            239,
            29,
            &format!("Rust    /    {}p    /    {}", f.h, ram(v.native)),
            14,
            0xbfbad9,
            550,
            DT_RIGHT,
        );
        self.fill(24, h - 51, w - 48, 4, DARK);
        let ms = f.ms;
        if let Some(px) = ((w - 48) as u64)
            .saturating_mul(ms.min(v.duration))
            .checked_div(v.duration)
        {
            self.fill(24, h - 51, px as i32, 4, LIME);
            self.fill(22 + px as i32, h - 54, 5, 10, LIME);
            self.hit(Scrub, 23, h - 58, w - 46, 17);
        }
        self.button(
            Toggle,
            6,
            y,
            83,
            39,
            if v.ended {
                T::Replay.get()
            } else if v.paused {
                T::Play.get()
            } else {
                T::Pause.get()
            },
            INK,
            LIME,
        );
        self.button(Rewind, 90, y, 46, 39, "−10", INK, WHITE);
        self.button(Forward, 137, y, 46, 39, "+10", INK, WHITE);
        let times = format!("{}  /  {}", timestamp(ms), timestamp(v.duration));
        self.label(194, y, w - 608, 39, &times, 14, 0xd8d8e6, 550, 0);
        if v.sound {
            self.button(Quieter, w - 410, y, 32, 39, "−", INK, WHITE);
            self.button(
                Mute,
                w - 378,
                y,
                56,
                39,
                &format!("{}%", v.volume),
                INK,
                WHITE,
            );
            self.button(Louder, w - 322, y, 32, 39, "+", INK, WHITE);
        } else {
            self.label(
                w - 410,
                y,
                120,
                39,
                T::Silent.get(),
                14,
                MUTED,
                550,
                DT_CENTER,
            );
        }
        self.button(Mode, w - 284, y, 134, 39, T::FullSite.get(), DARK, WHITE);
        self.button(Expand, w - 149, y, 149, 39, T::Fullscreen.get(), INK, LIME);
    }
    fn waiting(&mut self) {
        use Action::*;
        let (w, h, v) = (self.w, self.h, self.v);
        self.fill(0, 0, w + 1, h + 1, INK);
        let y = h / 2 - 82;
        self.label(
            20,
            y,
            w - 40,
            25,
            T::ModeTitle.get(),
            16,
            LIME,
            650,
            DT_CENTER,
        );
        self.label(
            20,
            y + 36,
            w - 40,
            54,
            if v.transition {
                T::Closing.get()
            } else if v.problem.is_empty() {
                T::Opening.get()
            } else {
                &v.problem
            },
            20,
            WHITE,
            650,
            DT_CENTER,
        );
        self.button(
            Mode,
            w / 2 - 173,
            y + 108,
            187,
            45,
            T::FullSite.get(),
            LIME,
            INK,
        );
        self.button(
            Unload,
            w / 2 + 24,
            y + 108,
            149,
            45,
            T::Unload.get(),
            DARK,
            WHITE,
        );
    }
}
#[allow(clippy::too_many_arguments)]
pub unsafe fn playback(
    dc: HDC,
    map: &mut Map,
    v: &View,
    width: i32,
    height: i32,
    dpi: i32,
    full: bool,
    dirty: RECT,
) {
    let mut c = Canvas {
        d: dc,
        w: logical(width, dpi),
        h: logical(height, dpi),
        dpi,
        v,
        map: vec![],
    };
    if v.web_video {
        if !full {
            c.web_controls();
        }
        *map = c.map;
        return;
    }
    let Some(f) = v.frame.as_ref() else {
        c.waiting();
        *map = c.map;
        return;
    };
    let area = picture(width, height, dpi, full);
    if dirty.top < area.bottom {
        frame(dc, area, f);
    }
    if full {
        if map.is_empty() {
            map.push((area, Action::Toggle));
        }
        return;
    }
    if dirty.bottom <= area.bottom && !map.is_empty() {
        return;
    }
    // Buffer just the short control strip. Video goes directly to the DC.
    let strip = height - area.bottom;
    let buf = CreateCompatibleDC(dc);
    let bitmap = CreateCompatibleBitmap(dc, width, strip);
    if !buf.is_null() && !bitmap.is_null() {
        let old = SelectObject(buf, bitmap);
        SetViewportOrgEx(buf, 0, -area.bottom, std::ptr::null_mut());
        c.d = buf;
        c.controls();
        BitBlt(
            dc,
            0,
            area.bottom,
            width,
            strip,
            buf,
            0,
            area.bottom,
            SRCCOPY,
        );
        SelectObject(buf, old);
    } else {
        c.controls();
    }
    if !bitmap.is_null() {
        DeleteObject(bitmap);
    }
    if !buf.is_null() {
        DeleteDC(buf);
    }
    *map = c.map;
}
fn timestamp(ms: u64) -> String {
    let t = ms / 1000;
    if t < 3600 {
        format!("{:02}:{:02}", t / 60, t % 60)
    } else {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    }
}
unsafe fn frame(dc: HDC, r: RECT, f: &crate::native::Frame) {
    let (a, b) = (r.right - r.left, r.bottom - r.top);
    if a <= 0 || b <= 0 {
        return;
    }
    let mut info = BITMAPINFO::default();
    let hdr = &mut info.bmiHeader;
    hdr.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    hdr.biWidth = (f.stride / 4) as i32;
    hdr.biHeight = -(f.h as i32);
    hdr.biBitCount = 32;
    hdr.biPlanes = 1;
    let (mut w, mut h) = (a, b);
    if i64::from(a) * f.h as i64 > i64::from(b) * f.w as i64 {
        w = (b as i64 * f.w as i64 / f.h as i64) as i32
    } else {
        h = (a as i64 * f.h as i64 / f.w as i64) as i32;
    }
    let x = r.left + (a - w) / 2;
    let y = r.top + (b - h) / 2;
    let black = GetStockObject(BLACK_BRUSH) as HBRUSH;
    for bar in [
        RECT {
            left: r.left,
            top: r.top,
            right: x,
            bottom: r.bottom,
        },
        RECT {
            left: x + w,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        },
        RECT {
            left: x,
            top: r.top,
            right: x + w,
            bottom: y,
        },
        RECT {
            left: x,
            top: y + h,
            right: x + w,
            bottom: r.bottom,
        },
    ] {
        if bar.right > bar.left && bar.bottom > bar.top {
            FillRect(dc, &bar, black);
        }
    }
    SetStretchBltMode(dc, COLORONCOLOR);
    StretchDIBits(
        dc,
        x,
        y,
        w,
        h,
        0,
        0,
        f.w as i32,
        f.h as i32,
        f.pixels.as_ptr().cast(),
        &info,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
}
