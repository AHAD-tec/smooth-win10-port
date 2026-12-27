//! Undo close (Ctrl+Alt+U), a visiting UFO (Ctrl+Alt+Y) and a bonsai for the season.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::{w, BOOL, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static UNDO: AtomicBool = AtomicBool::new(false);
pub static UFO: AtomicBool = AtomicBool::new(false);
pub static BONSAI: AtomicBool = AtomicBool::new(false);

unsafe fn class(h: HWND) -> String {
    unsafe {
        let mut b = [0u16; 64];
        let n = GetClassNameW(h, &mut b) as usize;
        String::from_utf16_lossy(&b[..n])
    }
}

/// Explorer's address bar reads "Address: C:\folder".
unsafe extern "system" fn address(h: HWND, l: LPARAM) -> BOOL {
    unsafe {
        if class(h) == "ToolbarWindow32" {
            let mut b = [0u16; 600];
            let mut n = 0usize;
            SendMessageTimeoutW(h, WM_GETTEXT, WPARAM(600), LPARAM(b.as_mut_ptr() as isize), SMTO_ABORTIFHUNG, 80, Some(&mut n));
            let text = String::from_utf16_lossy(&b[..n.min(599)]);
            if let Some(path) = text.strip_prefix("Address: ") {
                *(l.0 as *mut String) = path.to_string();
                return false.into();
            }
        }
        true.into()
    }
}

/// What it takes to open this window again: (is a folder, path).
unsafe fn target(h: HWND) -> Option<(bool, String)> {
    unsafe {
        if class(h) == "CabinetWClass" {
            let mut path = String::new();
            let _ = EnumChildWindows(Some(h), Some(address), LPARAM(&mut path as *mut _ as isize));
            if !path.contains('\\') {
                // Known folders show only their name.
                let known = ["Downloads", "Documents", "Desktop", "Pictures", "Videos", "Music"];
                path = if known.contains(&path.as_str()) { format!("shell:{}", if path == "Documents" { "Personal" } else if path == "Videos" { "My Video" } else if path == "Music" { "My Music" } else if path == "Pictures" { "My Pictures" } else { &path }) } else { String::new() };
            }
            return Some((true, path));
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() {
            return None;
        }
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 600];
        let mut n = 600;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        let path = String::from_utf16_lossy(&b[..n as usize]);
        (ok && !path.ends_with("ApplicationFrameHost.exe")).then_some((false, path))
    }
}

unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if IsWindowVisible(h).as_bool() && ex & WS_EX_TOOLWINDOW.0 == 0 && GetWindowTextLengthW(h) > 0 && GetWindow(h, GW_OWNER).map_or(true, |o| o.0.is_null()) {
            (*(l.0 as *mut Vec<HWND>)).push(h);
        }
        true.into()
    }
}

unsafe fn shape(dc: HDC, colour: u32, round: bool, x: i32, y: i32, rx: i32, ry: i32) {
    unsafe {
        let brush = CreateSolidBrush(COLORREF(colour));
        let old = SelectObject(dc, brush.into());
        SelectObject(dc, GetStockObject(NULL_PEN));
        if round {
            let _ = Ellipse(dc, x - rx, y - ry, x + rx, y + ry);
        } else {
            let _ = Rectangle(dc, x - rx, y - ry, x + rx, y + ry);
        }
        SelectObject(dc, old);
        let _ = DeleteObject(brush.into());
    }
}

/// A branch and its two children; leaves at the tips. Colours are 0x00BBGGRR.
unsafe fn branch(dc: HDC, x: f32, y: f32, a: f32, len: f32, depth: i32, season: u32, sway: f32) {
    unsafe {
        let (ex, ey) = (x + a.cos() * len, y + a.sin() * len);
        let pen = CreatePen(PS_SOLID, depth * 2, COLORREF(0x0028_466E));
        let old = SelectObject(dc, pen.into());
        let _ = MoveToEx(dc, x as i32, y as i32, None);
        let _ = LineTo(dc, ex as i32, ey as i32);
        SelectObject(dc, old);
        let _ = DeleteObject(pen.into());
        if depth > 1 {
            branch(dc, ex, ey, a - 0.6 + sway, len * 0.76, depth - 1, season, sway);
            branch(dc, ex, ey, a + 0.55 + sway, len * 0.72, depth - 1, season, sway);
        } else {
            let (leaf, size) = match season { 1 => (0x00FF_F0DC, 4), 2 => (0x00C8_96FF, 8), 4 => (0x0020_78DC, 6), _ => (0x0050_C846, 10) };
            shape(dc, leaf, true, ex as i32, ey as i32, size, size - 1);
        }
    }
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let make = |ex: WINDOW_EX_STYLE, w_: i32, h: i32| {
            // 0x100 lets a STATIC window take clicks.
            let win = CreateWindowExW(ex, w!("STATIC"), None, WS_POPUP | WINDOW_STYLE(0x100), 0, 0, w_, h, None, None, None, None).unwrap_or_default();
            let _ = SetLayeredWindowAttributes(win, COLORREF(0), 255, LWA_COLORKEY);
            win
        };
        let tree = make(ex, 160, 160);
        let ship = make(ex | WS_EX_TRANSPARENT, 140, 190);
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let _ = SetWindowPos(tree, None, sw - 180, sh - 320, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = RegisterHotKey(None, 15, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'U' as u32);
        let _ = RegisterHotKey(None, 16, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'Y' as u32);
        SetTimer(None, 0, 40, None);
        let born = std::time::Instant::now();
        let mut open: Vec<(HWND, (bool, String))> = vec![];
        let mut closed: Vec<(bool, String)> = vec![];
        // Seconds into the current visit, below zero until the next one.
        let (mut visit, mut ticks, mut icon_y) = (-30.0f32, 0u32, 200);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            match m.message {
                WM_LBUTTONDOWN => {
                    let _ = ReleaseCapture();
                    SendMessageW(tree, WM_NCLBUTTONDOWN, Some(WPARAM(2)), None);
                }
                WM_HOTKEY if m.wParam.0 == 16 => visit = 0.0,
                WM_HOTKEY if UNDO.load(Relaxed) => {
                    if let Some((folder, path)) = closed.pop() {
                        let mut c = std::process::Command::new(if folder { "explorer.exe" } else { &path });
                        if folder && !path.is_empty() {
                            c.arg(&path);
                        }
                        let _ = c.spawn();
                    }
                }
                WM_TIMER => {
                    ticks += 1;
                    // Once a second: note what is open and what has gone.
                    if ticks % 25 == 0 && UNDO.load(Relaxed) {
                        let mut now: Vec<HWND> = vec![];
                        let _ = EnumWindows(Some(collect), LPARAM(&mut now as *mut _ as isize));
                        open.retain(|(h, t)| {
                            let alive = IsWindow(Some(*h)).as_bool();
                            if !alive {
                                closed.push(t.clone());
                            }
                            alive
                        });
                        for h in now {
                            if let Some(t) = target(h) {
                                match open.iter_mut().find(|o| o.0 == h) {
                                    Some(o) => o.1 = t,
                                    None => open.push((h, t)),
                                }
                            }
                        }
                        if closed.len() > 20 {
                            closed.remove(0);
                        }
                    }
                    let front = GetForegroundWindow();
                    let mut r = RECT::default();
                    let _ = GetWindowRect(front, &mut r);
                    let full = r.right - r.left >= sw && r.bottom - r.top >= sh && !matches!(class(front).as_str(), "Progman" | "WorkerW");
                    let season = crate::season::now();
                    if BONSAI.load(Relaxed) && !full {
                        let _ = ShowWindow(tree, SW_SHOWNOACTIVATE);
                        if ticks % 5 == 0 {
                            let dc = GetDC(Some(tree));
                            let _ = PatBlt(dc, 0, 0, 160, 160, BLACKNESS);
                            // It grows for two hours.
                            let grown = (born.elapsed().as_secs_f32() / 7200.0).min(1.0);
                            let sway = (ticks as f32 * 0.03).sin() * 0.04;
                            branch(dc, 80.0, 138.0, -std::f32::consts::FRAC_PI_2, 24.0 + 14.0 * grown, 3 + (grown * 2.0) as i32, season, sway);
                            shape(dc, 0x0050_64B4, false, 80, 147, 34, 10);
                            shape(dc, 0x0070_8CDC, false, 80, 138, 40, 4);
                            if season == 4 {
                                shape(dc, 0x0020_78DC, true, 40 + (ticks / 5 % 17) as i32 * 4, 40 + (ticks / 5 % 25) as i32 * 4, 5, 3);
                            }
                            ReleaseDC(Some(tree), dc);
                        }
                    } else {
                        let _ = ShowWindow(tree, SW_HIDE);
                    }
                    visit += 0.04;
                    if UFO.load(Relaxed) && !full && visit >= 0.0 {
                        if visit < 0.05 {
                            icon_y = 120 + (born.elapsed().as_millis() % (sh as u128 / 2)) as i32;
                        }
                        // Fly in, beam up, leave, come back, put it down, leave.
                        let away = |t: f32| t.clamp(0.0, 1.0);
                        let gone = away((visit - 4.0) / 1.5) - away((visit - 7.0) / 1.5) + away((visit - 11.0) / 1.5) + (1.0 - away(visit / 1.5));
                        let beaming = (1.5..4.0).contains(&visit) || (8.5..11.0).contains(&visit);
                        let lift = away((visit - 1.8) / 2.0) - away((visit - 8.8) / 2.0);
                        let x = 30 + (gone * sw as f32) as i32;
                        let _ = SetWindowPos(ship, Some(HWND_TOPMOST), x, icon_y - 130, 140, 190, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                        let dc = GetDC(Some(ship));
                        let _ = PatBlt(dc, 0, 0, 140, 190, BLACKNESS);
                        if beaming {
                            for i in 0..14 {
                                shape(dc, if (i + ticks as i32 / 3) % 3 == 0 { 0x00C0_FFFF } else { 0x0060_E0C0 }, false, 70, 55 + i * 9, 14 + i * 3, 2);
                            }
                        }
                        // The borrowed icon: a little folder.
                        if (0.0..12.5).contains(&visit) {
                            let y = 140 - (lift * 90.0) as i32;
                            shape(dc, 0x0040_B4F0, false, 62, y - 14, 10, 5);
                            shape(dc, 0x0060_D2FF, false, 70, y, 19, 14);
                        }
                        shape(dc, 0x00F0_E6A0, true, 70, 28, 26, 22);
                        shape(dc, 0x00B4_A0A0, true, 70, 42, 62, 16);
                        for i in 0..5 {
                            shape(dc, if (i + ticks as i32 / 4) % 2 == 0 { 0x0040_40FF } else { 0x0050_FFFF }, true, 26 + i * 22, 44, 5, 4);
                        }
                        ReleaseDC(Some(ship), dc);
                        if visit > 12.5 {
                            visit = -240.0;
                        }
                    } else {
                        let _ = ShowWindow(ship, SW_HIDE);
                    }
                }
                _ => {
                    DispatchMessageW(&m);
                }
            }
        }
    });
}
