//! Seasons (Pakistan's calendar): the backdrop colours and what drifts over the bar.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// 0 by month, 1 winter, 2 spring, 3 summer, 4 autumn, 5 off.
pub static PICK: AtomicU32 = AtomicU32::new(0);

/// 1 to 4, or 5 for off.
pub fn now() -> u32 {
    let p = PICK.load(Relaxed);
    if p != 0 {
        return p;
    }
    // Pakistan is five hours ahead of UTC.
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) + 5 * 3600;
    let z = (secs / 86400) as i64 + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let mp = (5 * (doe - (365 * yoe + yoe / 4 - yoe / 100)) + 2) / 153;
    match if mp < 10 { mp + 3 } else { mp - 9 } {
        12 | 1 | 2 => 1,
        3 | 4 => 2,
        5..=9 => 3,
        _ => 4,
    }
}

/// Corner colours of the default backdrop, as red, green, blue.
pub fn colours() -> [[f32; 3]; 4] {
    match now() {
        1 => [[80.0, 110.0, 210.0], [150.0, 190.0, 240.0], [30.0, 50.0, 120.0], [70.0, 90.0, 160.0]],
        2 => [[190.0, 90.0, 170.0], [255.0, 150.0, 190.0], [90.0, 50.0, 120.0], [150.0, 70.0, 120.0]],
        3 => [[20.0, 150.0, 120.0], [210.0, 190.0, 60.0], [10.0, 80.0, 70.0], [60.0, 110.0, 50.0]],
        4 => [[170.0, 70.0, 40.0], [235.0, 140.0, 40.0], [90.0, 40.0, 30.0], [130.0, 60.0, 30.0]],
        _ => [[80.0, 57.0, 192.0], [190.0, 70.0, 125.0], [40.0, 45.0, 120.0], [115.0, 50.0, 135.0]],
    }
}

/// Snow, petals, fireflies or leaves over the bar.
pub fn start() {
    std::thread::spawn(|| unsafe {
        const H: i32 = 80;
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(win) = CreateWindowExW(ex, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) else { return };
        let _ = SetLayeredWindowAttributes(win, COLORREF(0), 215, LWA_COLORKEY);
        let screen = GetDC(None);
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, sw, H);
        SelectObject(mem, bmp.into());
        ReleaseDC(None, screen);
        SetTimer(None, 0, 50, None);
        let mut t = 0.0f32;
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message != WM_TIMER {
                DispatchMessageW(&m);
                continue;
            }
            t += 0.05;
            let s = now();
            let mut r = RECT::default();
            let front = GetForegroundWindow();
            let _ = GetWindowRect(front, &mut r);
            let mut name = [0u16; 16];
            let n = GetClassNameW(front, &mut name) as usize;
            let desktop = matches!(String::from_utf16_lossy(&name[..n]).as_str(), "Progman" | "WorkerW");
            if s == 5 || (!desktop && r.right - r.left >= sw && r.bottom - r.top >= sh) {
                let _ = ShowWindow(win, SW_HIDE);
                continue;
            }
            let _ = PatBlt(mem, 0, 0, sw, H, BLACKNESS);
            // Colours are 0x00BBGGRR.
            let (colour, fall, wide, tall) = match s {
                1 => (0x00FF_F6F0, 22.0, 3, 3),
                2 => (0x00C8_A0FF, 18.0, 5, 3),
                3 => (0x0060_F0FF, 0.0, 2, 2),
                _ => (0x0020_80E0, 26.0, 6, 3),
            };
            let brush = CreateSolidBrush(COLORREF(colour));
            let old = SelectObject(mem, brush.into());
            SelectObject(mem, GetStockObject(NULL_PEN));
            for i in 0..45 {
                let f = i as f32;
                // Fireflies wander and blink; everything else falls.
                if s == 3 && (t * 2.0 + f).sin() < -0.2 {
                    continue;
                }
                let x = ((f * 137.5 + t * 9.0 + (t * 1.3 + f).sin() * 16.0) % sw as f32) as i32;
                let y = if fall == 0.0 { (40.0 + (t * 0.8 + f * 2.3).sin() * 34.0) as i32 } else { ((t * (fall + f % 7.0) + f * 31.0) % H as f32) as i32 };
                let _ = Ellipse(mem, x - wide, y - tall, x + wide, y + tall);
            }
            SelectObject(mem, old);
            let _ = DeleteObject(brush.into());
            let _ = SetWindowPos(win, Some(HWND_TOPMOST), 0, sh - H, sw, H, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let out = GetDC(Some(win));
            let _ = BitBlt(out, 0, 0, sw, H, Some(mem), 0, 0, SRCCOPY);
            ReleaseDC(Some(win), out);
        }
    });
}
