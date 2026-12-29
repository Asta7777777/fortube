//! Own the Windows frame while a video fills the screen. Keep workspace
//! coordinates in WINDOWPLACEMENT, screen coordinates in the monitor RECT.
use std::mem::size_of;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};

pub struct Windowed {
    style: u32,
    edges: u32,
    placement: WINDOWPLACEMENT,
}
const EDGES: u32 = WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_DLGMODALFRAME | WS_EX_STATICEDGE;

pub unsafe fn monitor_bounds(hwnd: HWND) -> Option<RECT> {
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    (GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m) != 0)
        .then_some(m.rcMonitor)
}

pub unsafe fn fit(hwnd: HWND, r: RECT) -> bool {
    SetWindowPos(
        hwnd,
        HWND_TOP,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        SWP_FRAMECHANGED | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_NOZORDER,
    ) != 0
}

impl Windowed {
    pub unsafe fn enter(hwnd: HWND) -> Option<Self> {
        let bounds = monitor_bounds(hwnd)?;
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if GetWindowPlacement(hwnd, &mut placement) == 0 || IsIconic(hwnd) != 0 {
            return None;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let saved = Self {
            style,
            edges: ex & EDGES,
            placement,
        };
        let popup = (style & !(WS_OVERLAPPEDWINDOW | WS_MAXIMIZE)) | WS_POPUP;
        SetWindowLongW(hwnd, GWL_STYLE, popup as i32);
        SetWindowLongW(hwnd, GWL_EXSTYLE, (ex & !EDGES) as i32);
        if !fit(hwnd, bounds) {
            saved.restore(hwnd);
            return None;
        }
        Some(saved)
    }

    pub unsafe fn restore(mut self, hwnd: HWND) {
        // Do not undo a pin/unpin made through the tray during playback.
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let mut style = self.style & !WS_MAXIMIZE;
        if IsIconic(hwnd) != 0 {
            style |= WS_MINIMIZE;
            if self.placement.showCmd == SW_SHOWMAXIMIZED as u32 {
                self.placement.flags |= WPF_RESTORETOMAXIMIZED;
            }
            self.placement.showCmd = SW_SHOWMINNOACTIVE as u32;
        }
        SetWindowLongW(hwnd, GWL_STYLE, style as i32);
        SetWindowLongW(hwnd, GWL_EXSTYLE, ((ex & !EDGES) | self.edges) as i32);
        SetWindowPlacement(hwnd, &self.placement);
        SetWindowPos(
            hwnd,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE
                | SWP_NOSIZE
                | SWP_FRAMECHANGED
                | SWP_NOOWNERZORDER
                | SWP_NOZORDER
                | SWP_NOACTIVATE,
        );
    }
}
