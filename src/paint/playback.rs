use super::*;
pub const WEB_BAR: i32 = 42;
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
            format!("{}   /   {}", "WebView2", ram(web.saturating_add(v.native)))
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
    _dirty: RECT,
) {
    let mut c = Canvas {
        d: dc,
        w: logical(width, dpi),
        h: logical(height, dpi),
        dpi,
        v,
        map: vec![],
    };
    if !full {
        c.web_controls();
    }
    *map = c.map;
}
