//! Ctrl+Alt+Z: lightning strikes the window under the mouse; a frozen one dies.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static ON: AtomicBool = AtomicBool::new(false);

unsafe fn strike(win: HWND) {
    unsafe {
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let target = GetAncestor(WindowFromPoint(at), GA_ROOT);
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let _ = SetWindowPos(win, Some(HWND_TOPMOST), 0, 0, sw, sh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let dc = GetDC(Some(win));
        let mut seed = (at.x as u32).wrapping_mul(2_654_435_761) | 1;
        for flash in 0..8 {
            let _ = PatBlt(dc, 0, 0, sw, sh, BLACKNESS);
            if flash % 3 != 2 {
                // A jagged path from the top of the screen down to the mouse.
                let mut path = vec![];
                for i in 0..=14 {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let jag = if i == 14 { 0 } else { (seed % 90) as i32 - 45 };
                    path.push(POINT { x: at.x + jag, y: at.y * i / 14 });
                }
                // Colours are 0x00BBGGRR: blue glow, pale middle, white core.
                for (width, colour) in [(16, 0x00E0_6030), (8, 0x00FF_C080), (3, 0x00FF_FFFF)] {
                    let pen = CreatePen(PS_SOLID, width, COLORREF(colour));
                    let old = SelectObject(dc, pen.into());
                    let _ = Polyline(dc, &path);
                    SelectObject(dc, old);
                    let _ = DeleteObject(pen.into());
                }
            }
            std::thread::sleep(Duration::from_millis(45));
        }
        ReleaseDC(Some(win), dc);
        let _ = ShowWindow(win, SW_HIDE);
        // Only a window Windows calls "not responding" is ended.
        if IsHungAppWindow(target).as_bool() {
            let mut pid = 0;
            GetWindowThreadProcessId(target, Some(&mut pid));
            if pid != std::process::id() {
                if let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                    let _ = TerminateProcess(p, 1);
                    let _ = CloseHandle(p);
                }
            }
        }
    }
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(win) = CreateWindowExW(ex, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) else { return };
        let _ = SetLayeredWindowAttributes(win, COLORREF(0), 255, LWA_COLORKEY);
        let _ = RegisterHotKey(None, 9, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'Z' as u32);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_HOTKEY && ON.load(Relaxed) {
                strike(win);
            }
            DispatchMessageW(&m);
        }
    });
}
