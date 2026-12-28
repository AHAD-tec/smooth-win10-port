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

pub fn start() {
    std::thread::spawn(|| unsafe {
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let make = |ex: WINDOW_EX_STYLE, w_: i32, h: i32| {
            // 0x100 lets a STATIC window take clicks.
            let win = CreateWindowExW(ex, w!("STATIC"), None, WS_POPUP | WINDOW_STYLE(0x100), 0, 0, w_, h, None, None, None, None).unwrap_or_default();
                        win
        };
        let tree = make(ex, 160, 160);
        let ship = make(ex | WS_EX_TRANSPARENT, 140, 190);
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let _ = SetWindowPos(tree, None, sw - 180, sh - 320, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        crate::extras::bind(15);
        crate::extras::bind(16);
        SetTimer(None, 0, 40, None);
        let born = std::time::Instant::now();
        let (Some(mut pot), Some(mut saucer)) = (crate::art::Canvas::new(170, 204), crate::art::Canvas::new(140, 190)) else { return };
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
                        if ticks % 3 == 0 {
                            let grown = (born.elapsed().as_secs_f32() / 7200.0).min(1.0);
                            crate::art::bonsai(&mut pot, ticks as f32 * 0.04, season, grown);
                            pot.show(tree, None);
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
                        let lift = (0.0..12.5).contains(&visit).then_some(lift);
                        crate::art::ufo(&mut saucer, visit, beaming, lift);
                        saucer.show(ship, None);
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
