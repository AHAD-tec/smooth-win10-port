//! Black hole (drop files in), window bubbles (Ctrl+Alt+B) and the typing combo.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static HOLE: AtomicBool = AtomicBool::new(false);
pub static COMBO: AtomicBool = AtomicBool::new(false);
pub static BUBBLE: AtomicBool = AtomicBool::new(false);
pub static TYPED: AtomicU32 = AtomicU32::new(0);
const N: i32 = 36;

struct Bubble { win: HWND, src: HWND, thumb: isize, w: i32, h: i32 }

fn saved() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("smooth-hole.txt")
}

/// Send the dropped files to the Recycle Bin.
unsafe fn swallow(drop: HDROP) {
    unsafe {
        let mut list: Vec<u16> = vec![];
        for i in 0..DragQueryFileW(drop, u32::MAX, None) {
            let mut b = [0u16; 1024];
            let n = DragQueryFileW(drop, i, Some(&mut b)) as usize;
            list.extend_from_slice(&b[..n]);
            list.push(0);
        }
        list.push(0);
        DragFinish(drop);
        let mut op = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: PCWSTR(list.as_ptr()),
            // Undoable, and it warns first if a file is too big for the bin.
            fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_WANTNUKEWARNING.0) as u16,
            ..Default::default()
        };
        SHFileOperationW(&mut op);
    }
}

/// A spinning accretion disc around a black centre.
fn paint(px: &mut [u32], t: f32, gulp: f32) {
    for (i, p) in px.iter_mut().enumerate() {
        let half = N as f32 / 2.0;
        let (x, y) = ((i as i32 % N) as f32 - half, (i as i32 / N) as f32 - half);
        let (r, th) = ((x * x + y * y).sqrt() / half, y.atan2(x));
        let core = 0.30 + gulp * 0.14;
        let swirl = 0.55 + 0.45 * (3.0 * th + 11.0 * r - t * 5.0).sin();
        let disc = (-(r - core - 0.22).powi(2) / 0.025).exp() * swirl;
        let ring = (-(r - core - 0.03).powi(2) / 0.0008).exp();
        let inside = ((core - r) * half).clamp(0.0, 1.0);
        let a = (inside + disc + ring).min(1.0) * ((1.0 - r) * 8.0).clamp(0.0, 1.0);
        let hot = (1.0 - (r - core) * 2.2).clamp(0.0, 1.0);
        let c = |low: f32, high: f32| (((low + (high - low) * hot) * disc + 255.0 * ring) * (1.0 - inside)).min(255.0 * a) as u32;
        *p = ((a * 255.0) as u32) << 24 | c(150.0, 255.0) << 16 | c(60.0, 170.0) << 8 | c(255.0, 90.0);
    }
}

unsafe fn window(ex: WINDOW_EX_STYLE) -> HWND {
    // 0x100 is SS_NOTIFY, so that a STATIC window takes clicks.
    unsafe { CreateWindowExW(ex | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), None, WS_POPUP | WINDOW_STYLE(0x100), 0, 0, 0, 0, None, None, None, None).unwrap_or_default() }
}

unsafe fn size(b: &mut Bubble, width: i32) {
    unsafe {
        b.h = b.h * width / b.w.max(1);
        b.w = width;
        let _ = SetWindowPos(b.win, None, 0, 0, b.w, b.h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = SetWindowRgn(b.win, Some(CreateRoundRectRgn(0, 0, b.w, b.h, 28, 28)), true);
        let mut p = DWM_THUMBNAIL_PROPERTIES::default();
        p.dwFlags = DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE;
        p.rcDestination = RECT { left: 0, top: 0, right: b.w, bottom: b.h };
        p.fVisible = true.into();
        let _ = DwmUpdateThumbnailProperties(b.thumb, &p);
    }
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        let hole = window(WS_EX_LAYERED);
        DragAcceptFiles(hole, true);
        let fire = window(WS_EX_LAYERED | WS_EX_TRANSPARENT);
        let _ = SetLayeredWindowAttributes(fire, COLORREF(0), 235, LWA_COLORKEY);
        let dc = CreateCompatibleDC(None);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: N, biHeight: -N, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
        SelectObject(dc, bmp.into());
        let px = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (N * N) as usize);
        let font = CreateFontW(44, 0, 0, 0, 900, 1, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, NONANTIALIASED_QUALITY, 0, w!("Segoe UI"));
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let mut at = POINT { x: sw - N - 8, y: sh - N - 4 };
        if let Ok(s) = std::fs::read_to_string(saved()) {
            let mut n = s.split(' ').filter_map(|v| v.parse::<i32>().ok());
            if let (Some(x), Some(y)) = (n.next(), n.next()) {
                at = POINT { x: x.clamp(0, sw - N), y: y.clamp(0, sh - N) };
            }
        }
        crate::extras::bind(11);
        SetTimer(None, 0, 33, None);
        let mut bubbles: Vec<Bubble> = vec![];
        // What is being dragged, where it was grabbed, and whether it has moved.
        let mut drag: Option<(HWND, POINT, bool)> = None;
        let (mut t, mut gulp, mut combo, mut idle, mut seen) = (0.0f32, 0.0f32, 0u32, 0.0f32, 0u32);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            match m.message {
                WM_DROPFILES => {
                    gulp = 1.0;
                    swallow(HDROP(m.wParam.0 as *mut _));
                }
                WM_LBUTTONDOWN => {
                    let p = POINT { x: (m.lParam.0 & 0xFFFF) as i16 as i32, y: (m.lParam.0 >> 16) as i16 as i32 };
                    drag = Some((m.hwnd, p, false));
                }
                // Wheel over a bubble resizes it.
                WM_MOUSEWHEEL => {
                    let step = if (m.wParam.0 >> 16) as i16 > 0 { 40 } else { -40 };
                    if let Some(b) = bubbles.iter_mut().find(|b| b.win == m.hwnd) {
                        let width = (b.w + step).clamp(160, 900);
                        size(b, width);
                    }
                }
                WM_HOTKEY if BUBBLE.load(Relaxed) => {
                    let src = GetForegroundWindow();
                    let mut r = RECT::default();
                    let mut name = [0u16; 16];
                    let n = GetClassNameW(src, &mut name) as usize;
                    if matches!(String::from_utf16_lossy(&name[..n]).as_str(), "Progman" | "WorkerW") || GetWindowRect(src, &mut r).is_err() {
                        continue;
                    }
                    let win = window(WINDOW_EX_STYLE(0));
                    if let Ok(thumb) = DwmRegisterThumbnail(win, src) {
                        let mut b = Bubble { win, src, thumb, w: (r.right - r.left).max(1), h: (r.bottom - r.top).max(1) };
                        size(&mut b, 360);
                        let _ = SetWindowPos(win, None, sw - 390, 30 + 40 * bubbles.len() as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                        // Behind everything, not minimised, so that the view stays live.
                        let _ = SetWindowPos(src, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                        bubbles.push(b);
                    } else {
                        let _ = DestroyWindow(win);
                    }
                }
                WM_TIMER => {
                    t += 0.033;
                    gulp = (gulp - 0.03).max(0.0);
                    if let Some((win, grab, moved)) = &mut drag {
                        let mut c = POINT::default();
                        let _ = GetCursorPos(&mut c);
                        let mut r = RECT::default();
                        let _ = GetWindowRect(*win, &mut r);
                        let (x, y) = (c.x - grab.x, c.y - grab.y);
                        *moved |= (x - r.left).abs() + (y - r.top).abs() > 4;
                        if *moved {
                            let _ = SetWindowPos(*win, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                            if *win == hole {
                                at = POINT { x, y };
                            }
                        }
                        if GetAsyncKeyState(VK_LBUTTON.0 as i32) >= 0 {
                            // A click without a drag brings the window back.
                            if !*moved {
                                if let Some(i) = bubbles.iter().position(|b| b.win == *win) {
                                    let b = bubbles.remove(i);
                                    let _ = DwmUnregisterThumbnail(b.thumb);
                                    let _ = DestroyWindow(b.win);
                                    let _ = SetForegroundWindow(b.src);
                                }
                            }
                            if *win == hole {
                                let _ = std::fs::write(saved(), format!("{} {}", at.x, at.y));
                            }
                            drag = None;
                        }
                    }
                    let docked = crate::dock::get(2);
                    if let Some(d) = docked {
                        at = POINT { x: (d.left + d.right - N) / 2, y: (d.top + d.bottom - N) / 2 };
                        let _ = SetWindowPos(hole, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                    if docked.is_some() {
                        paint(px, t + gulp * 4.0, gulp);
                        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                        let _ = UpdateLayeredWindow(hole, None, Some(&at), Some(&SIZE { cx: N, cy: N }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                        let _ = ShowWindow(hole, SW_SHOWNOACTIVATE);
                    } else {
                        let _ = ShowWindow(hole, SW_HIDE);
                    }
                    let typed = TYPED.load(Relaxed);
                    if typed != seen {
                        combo += typed.wrapping_sub(seen);
                        (seen, idle) = (typed, 0.0);
                    } else {
                        idle += 0.033;
                        if idle > 1.5 {
                            combo = 0;
                        }
                    }
                    if COMBO.load(Relaxed) && combo >= 15 {
                        let _ = SetWindowPos(fire, Some(HWND_TOPMOST), sw / 2 - 130, sh - 170, 260, 110, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                        let wdc = GetDC(Some(fire));
                        let _ = PatBlt(wdc, 0, 0, 260, 110, BLACKNESS);
                        // Flames grow with the combo. Colours are 0x00BBGGRR.
                        let heat = (combo.min(150) / 3) as i32;
                        for (colour, scale) in [(0x0020_40E0u32, 10), (0x0000_90FF, 7), (0x0040_E0FF, 4)] {
                            let brush = CreateSolidBrush(COLORREF(colour));
                            let old = SelectObject(wdc, brush.into());
                            let pen = SelectObject(wdc, GetStockObject(NULL_PEN));
                            for i in 0..11 {
                                let wave = ((t * 13.0 + i as f32 * 2.1).sin() * 9.0) as i32;
                                let (x, top) = (30 + i * 20, 110 - (heat / 2 + 18 + wave) * scale / 10);
                                let _ = Ellipse(wdc, x - scale * 2, top, x + scale * 2, 130);
                            }
                            SelectObject(wdc, pen);
                            SelectObject(wdc, old);
                            let _ = DeleteObject(brush.into());
                        }
                        let old = SelectObject(wdc, font.into());
                        SetBkMode(wdc, TRANSPARENT);
                        SetTextColor(wdc, COLORREF(0x00FF_FFFF));
                        let text: Vec<u16> = format!("COMBO x{combo}").encode_utf16().collect();
                        let _ = TextOutW(wdc, 22, 4, &text);
                        SelectObject(wdc, old);
                        ReleaseDC(Some(fire), wdc);
                    } else {
                        let _ = ShowWindow(fire, SW_HIDE);
                    }
                    // Forget bubbles whose window has closed.
                    bubbles.retain(|b| {
                        let alive = IsWindow(Some(b.src)).as_bool();
                        if !alive {
                            let _ = DestroyWindow(b.win);
                        }
                        alive
                    });
                }
                _ => {
                    DispatchMessageW(&m);
                }
            }
        }
    });
}
