//! A second of anime impact when the bar starts: flash, speed lines, shock rings.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static ON: AtomicBool = AtomicBool::new(false);

pub fn start() {
    std::thread::spawn(|| unsafe {
        // Time for the settings to be read.
        std::thread::sleep(Duration::from_millis(900));
        if !ON.load(Relaxed) {
            return;
        }
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let Ok(win) = CreateWindowExW(ex, w!("STATIC"), None, WS_POPUP, 0, 0, sw, sh, None, None, None, None) else { return };
        let _ = SetLayeredWindowAttributes(win, COLORREF(0x0001_0101), 235, LWA_COLORKEY);
        let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
        let dc = GetDC(Some(win));
        let fill = |colour: u32| {
            let b = CreateSolidBrush(COLORREF(colour));
            FillRect(dc, &RECT { left: 0, top: 0, right: sw, bottom: sh }, b);
            let _ = DeleteObject(b.into());
        };
        let (cx, cy) = (sw / 2, sh - 60);
        for f in 0..30 {
            // 0x010101 is the see-through colour; two frames are pure impact.
            fill(match f { 0 | 3 => 0x00FF_FFFF, 1 | 2 => 0x0000_0000, _ => 0x0001_0101 });
            let pen = CreatePen(PS_SOLID, if f < 4 { 9 } else { 4 }, COLORREF(if f == 1 || f == 2 { 0x00FF_FFFF } else { 0x00FF_70B0 }));
            let old = SelectObject(dc, pen.into());
            let hollow = SelectObject(dc, GetStockObject(NULL_BRUSH));
            for i in 0..64 {
                let a = (i as f32 * 0.0981 + (f % 2) as f32 * 0.04) + std::f32::consts::PI;
                let from = 90.0 + f as f32 * 34.0 + ((i * 53) % 160) as f32;
                let to = from + 500.0 - f as f32 * 14.0;
                let _ = MoveToEx(dc, cx + (a.cos() * from) as i32, cy + (a.sin() * from) as i32, None);
                let _ = LineTo(dc, cx + (a.cos() * to) as i32, cy + (a.sin() * to) as i32);
            }
            let r = f * 46;
            let _ = Ellipse(dc, cx - r, cy - r / 2, cx + r, cy + r / 2);
            SelectObject(dc, hollow);
            SelectObject(dc, old);
            let _ = DeleteObject(pen.into());
            std::thread::sleep(Duration::from_millis(33));
        }
        ReleaseDC(Some(win), dc);
        let _ = DestroyWindow(win);
    });
}
