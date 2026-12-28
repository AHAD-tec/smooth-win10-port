//! Portals (Ctrl+Alt+click), screen destroyer (Ctrl+Alt+D) and the Alt+Tab wheel.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::core::{w, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static PORTAL: AtomicBool = AtomicBool::new(false);
pub static COLOR: AtomicU32 = AtomicU32::new(0);
pub static SMASH: AtomicBool = AtomicBool::new(false);
pub static WHEEL: AtomicBool = AtomicBool::new(false);
static TID: AtomicU32 = AtomicU32::new(0);
static OPEN: AtomicBool = AtomicBool::new(false);
static EATEN: AtomicBool = AtomicBool::new(false);
const P: i32 = 200;
const R: i32 = 440;

unsafe fn post(msg: u32, w: usize, l: isize) {
    unsafe {
        let _ = PostThreadMessageW(TID.load(Relaxed), msg, WPARAM(w), LPARAM(l));
    }
}
unsafe fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 }
}

unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 {
            if w.0 as u32 == WM_LBUTTONDOWN && PORTAL.load(Relaxed) && crate::extras::held_down(9) {
                let p = (*(l.0 as *const MSLLHOOKSTRUCT)).pt;
                EATEN.store(true, Relaxed);
                post(WM_APP + 1, p.x as usize, p.y as isize);
                return LRESULT(1);
            }
            if w.0 as u32 == WM_LBUTTONUP && EATEN.swap(false, Relaxed) {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

unsafe extern "system" fn keys(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if WHEEL.load(Relaxed) && k.vkCode == VK_TAB.0 as u32 && k.flags.0 & LLKHF_ALTDOWN.0 != 0 {
                if down {
                    OPEN.store(true, Relaxed);
                    post(WM_APP + 2, held(VK_SHIFT) as usize, 0);
                }
                return LRESULT(1);
            }
            if OPEN.load(Relaxed) && down && k.vkCode == VK_ESCAPE.0 as u32 {
                OPEN.store(false, Relaxed);
                post(WM_APP + 3, 0, 0);
                return LRESULT(1);
            }
            if !down && matches!(k.vkCode, 0xA4 | 0xA5) && OPEN.swap(false, Relaxed) {
                post(WM_APP + 3, 1, 0);
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
    unsafe {
        let list = &mut *(l.0 as *mut Vec<HWND>);
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if IsWindowVisible(h).as_bool() && cloaked == 0 && ex & WS_EX_TOOLWINDOW.0 == 0 && GetWindowTextLengthW(h) > 0 && GetWindow(h, GW_OWNER).map_or(true, |o| o.0.is_null()) && list.len() < 12 {
            list.push(h);
        }
        true.into()
    }
}

unsafe fn window(ex: WINDOW_EX_STYLE) -> HWND {
    unsafe { CreateWindowExW(ex | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP | WINDOW_STYLE(0x100), 0, 0, 0, 0, None, None, None, None).unwrap_or_default() }
}

/// Where the item `i` of `n` sits on the wheel.
fn spot(i: usize, n: usize) -> (i32, i32) {
    let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    (R / 2 + (a.cos() * 160.0) as i32, R / 2 + (a.sin() * 160.0) as i32)
}

unsafe fn wheel(win: HWND, list: &[HWND], sel: usize) {
    unsafe {
        let dc = GetDC(Some(win));
        let mem = CreateCompatibleDC(Some(dc));
        let bmp = CreateCompatibleBitmap(dc, R, R);
        SelectObject(mem, bmp.into());
        let disc = |x: i32, y: i32, r: i32, colour: u32| {
            let brush = CreateSolidBrush(COLORREF(colour));
            let old = SelectObject(mem, brush.into());
            SelectObject(mem, GetStockObject(NULL_PEN));
            let _ = Ellipse(mem, x - r, y - r, x + r, y + r);
            SelectObject(mem, old);
            let _ = DeleteObject(brush.into());
        };
        disc(R / 2, R / 2, R / 2, 0x0038_1E28);
        for (i, h) in list.iter().enumerate() {
            let (x, y) = spot(i, list.len());
            disc(x, y, 38, if i == sel { 0x00F0_8090 } else { 0x0058_3840 });
            let mut icon = 0usize;
            SendMessageTimeoutW(*h, WM_GETICON, WPARAM(1), LPARAM(0), SMTO_ABORTIFHUNG, 50, Some(&mut icon));
            if icon == 0 {
                icon = GetClassLongPtrW(*h, GCLP_HICON);
            }
            let _ = DrawIconEx(mem, x - 20, y - 20, HICON(icon as *mut _), 40, 40, 0, None, DI_NORMAL);
        }
        if let Some(h) = list.get(sel) {
            let mut title = [0u16; 128];
            let n = GetWindowTextW(*h, &mut title) as usize;
            SetBkMode(mem, TRANSPARENT);
            SetTextColor(mem, COLORREF(0x00FF_FFFF));
            let mut r = RECT { left: 100, top: R / 2 - 30, right: R - 100, bottom: R / 2 + 30 };
            DrawTextW(mem, &mut title[..n], &mut r, DT_CENTER | DT_WORDBREAK | DT_END_ELLIPSIS);
        }
        let _ = BitBlt(dc, 0, 0, R, R, Some(mem), 0, 0, SRCCOPY);
        let _ = DeleteDC(mem);
        let _ = DeleteObject(bmp.into());
        ReleaseDC(Some(win), dc);
    }
}

/// The portal: a swirl of colour, with a file card rising out of it when unloading.
fn portal(px: &mut [u32], t: f32, grow: f32, out: f32) {
    let (cr, cg, cb) = [(170.0, 90.0, 255.0), (40.0, 180.0, 255.0), (255.0, 140.0, 30.0), (60.0, 255.0, 140.0)][COLOR.load(Relaxed) as usize % 4];
    let half = P as f32 / 2.0;
    for (i, p) in px.iter_mut().enumerate() {
        let (x, y) = ((i as i32 % P) as f32 - half, (i as i32 / P) as f32 - half);
        let (r, th) = ((x * x + y * y).sqrt() / half / grow.max(0.01), y.atan2(x));
        let swirl = 0.6 + 0.4 * (5.0 * th + 14.0 * r - t * 9.0).sin();
        let glow = (-(r - 0.66).powi(2) / 0.018).exp();
        let a = if r < 0.66 { 0.92 } else { glow };
        let k = (glow * swirl * 1.4 + if r < 0.66 { 0.25 * r * swirl } else { 0.0 }).min(1.0);
        let c = |v: f32| (v * k * a) as u32;
        *p = ((a * 255.0) as u32) << 24 | c(cr) << 16 | c(cg) << 8 | c(cb);
        if out > 0.0 && x.abs() < 22.0 && (y + out * 55.0).abs() < 28.0 {
            *p = if (y + out * 55.0) % 9.0 > 6.0 && x.abs() < 15.0 { 0xFF90_90A8 } else { 0xFFF4_F4FA };
        }
    }
}

/// Copy the files to the clipboard and paste them into whatever has the keyboard.
unsafe fn paste(win: HWND, files: &[u16]) {
    unsafe {
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, 20 + files.len() * 2) else { return };
        let base = GlobalLock(mem).cast::<u8>();
        std::ptr::write_bytes(base, 0, 20);
        *base.cast::<u32>() = 20;
        *base.add(16).cast::<u32>() = 1;
        std::ptr::copy_nonoverlapping(files.as_ptr(), base.add(20).cast(), files.len());
        let _ = GlobalUnlock(mem);
        if OpenClipboard(Some(win)).is_ok() {
            let _ = EmptyClipboard();
            // 15 is CF_HDROP: a list of files.
            let _ = SetClipboardData(15, Some(HANDLE(mem.0)));
            let _ = CloseClipboard();
        }
        let key = |vk: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
        SendInput(&[key(VK_CONTROL, false), key(VK_V, false), key(VK_V, true), key(VK_CONTROL, true)], size_of::<INPUT>() as i32);
    }
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        TID.store(GetCurrentThreadId(), Relaxed);
        let _mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0);
        let _keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys), None, 0);
        crate::extras::bind(12);
        let gate = window(WS_EX_LAYERED);
        DragAcceptFiles(gate, true);
        let ring = window(WINDOW_EX_STYLE(0));
        let _ = SetWindowRgn(ring, Some(CreateEllipticRgn(0, 0, R, R)), false);
        let dc = CreateCompatibleDC(None);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: P, biHeight: -P, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
        SelectObject(dc, bmp.into());
        let px = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (P * P) as usize);
        SetTimer(None, 0, 33, None);
        // Portal: files held, open time, closing time, unloading, place and target.
        let (mut files, mut age, mut close, mut out, mut at, mut target) = (Vec::<u16>::new(), -1.0f32, 0.0f32, false, POINT::default(), HWND::default());
        let (mut list, mut sel, mut from) = (Vec::<HWND>::new(), 0usize, POINT::default());
        // Destroyer: its window, the cracked picture, frames of shaking.
        let mut wreck: Option<(HWND, HDC, HBITMAP, i32)> = None;
        let mut seed = 0x9E37_79B9u32;
        let mut rnd = move |n: u32| { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; (seed % n) as i32 };
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            match m.message {
                x if x == WM_APP + 1 => {
                    at = POINT { x: m.wParam.0 as i32, y: m.lParam.0 as i32 };
                    target = GetAncestor(WindowFromPoint(at), GA_ROOT);
                    (age, close, out) = (0.0, 0.0, !files.is_empty());
                }
                WM_DROPFILES => {
                    let drop = HDROP(m.wParam.0 as *mut _);
                    files.clear();
                    for i in 0..DragQueryFileW(drop, u32::MAX, None) {
                        let mut b = [0u16; 1024];
                        let n = DragQueryFileW(drop, i, Some(&mut b)) as usize;
                        files.extend_from_slice(&b[..n]);
                        files.push(0);
                    }
                    files.push(0);
                    DragFinish(drop);
                    close = 0.01;
                }
                WM_RBUTTONDOWN if m.hwnd == gate => close = 0.01,
                WM_RBUTTONDOWN => {
                    if let Some((win, mem, bmp, _)) = wreck.take() {
                        let _ = DestroyWindow(win);
                        let _ = DeleteDC(mem);
                        let _ = DeleteObject(bmp.into());
                    }
                }
                WM_LBUTTONDOWN => {
                    if let Some((win, mem, _, shake)) = &mut wreck {
                        if m.hwnd == *win {
                            let (x, y) = ((m.lParam.0 & 0xFFFF) as i16 as i32, (m.lParam.0 >> 16) as i16 as i32);
                            for (width, colour) in [(5, 0x0010_1010), (1, 0x00F0_F0F0)] {
                                let pen = CreatePen(PS_SOLID, width, COLORREF(colour));
                                let old = SelectObject(*mem, pen.into());
                                for ray in 0..11 {
                                    let mut a = ray as f32 * 0.57 + rnd(40) as f32 / 100.0;
                                    let (mut px_, mut py) = (x as f32, y as f32);
                                    let _ = MoveToEx(*mem, x, y, None);
                                    for _ in 0..(3 + rnd(5)) {
                                        a += (rnd(100) - 50) as f32 / 100.0;
                                        px_ += a.cos() * 34.0;
                                        py += a.sin() * 34.0;
                                        let _ = LineTo(*mem, px_ as i32, py as i32);
                                    }
                                }
                                SelectObject(*mem, old);
                                let _ = DeleteObject(pen.into());
                            }
                            let old = SelectObject(*mem, GetStockObject(BLACK_BRUSH));
                            let _ = Ellipse(*mem, x - 16, y - 13, x + 16, y + 13);
                            SelectObject(*mem, old);
                            *shake = 8;
                        }
                    }
                }
                WM_HOTKEY if SMASH.load(Relaxed) && wreck.is_none() => {
                    let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
                    let screen = GetDC(None);
                    let mem = CreateCompatibleDC(Some(screen));
                    let bmp = CreateCompatibleBitmap(screen, sw, sh);
                    SelectObject(mem, bmp.into());
                    let _ = BitBlt(mem, 0, 0, sw, sh, Some(screen), 0, 0, SRCCOPY);
                    ReleaseDC(None, screen);
                    let win = window(WINDOW_EX_STYLE(0));
                    let _ = SetWindowPos(win, Some(HWND_TOPMOST), 0, 0, sw, sh, SWP_SHOWWINDOW);
                    wreck = Some((win, mem, bmp, 1));
                }
                x if x == WM_APP + 2 => {
                    if list.is_empty() {
                        let _ = EnumWindows(Some(collect), LPARAM(&mut list as *mut _ as isize));
                        sel = 0;
                        let _ = GetCursorPos(&mut from);
                        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
                        let _ = SetWindowPos(ring, Some(HWND_TOPMOST), (sw - R) / 2, (sh - R) / 2, R, R, SWP_SHOWWINDOW | SWP_NOACTIVATE);
                    }
                    let n = list.len().max(1);
                    sel = (sel + if m.wParam.0 == 1 { n - 1 } else { 1 }) % n;
                    wheel(ring, &list, sel);
                }
                x if x == WM_APP + 3 => {
                    let _ = ShowWindow(ring, SW_HIDE);
                    if m.wParam.0 == 1 {
                        if let Some(h) = list.get(sel) {
                            if IsIconic(*h).as_bool() {
                                let _ = ShowWindow(*h, SW_RESTORE);
                            }
                            smooth_platform::wins::front(h.0 as isize);
                        }
                    }
                    list.clear();
                }
                WM_TIMER => {
                    // Pointing at an icon on the wheel picks it.
                    if !list.is_empty() {
                        wheel(ring, &list, sel);
                        wheel(ring, &list, sel);
                        let mut c = POINT::default();
                        let _ = GetCursorPos(&mut c);
                        if c != from {
                            from = c;
                            let mut r = RECT::default();
                            let _ = GetWindowRect(ring, &mut r);
                            for i in 0..list.len() {
                                let (x, y) = spot(i, list.len());
                                if i != sel && (c.x - r.left - x).abs() < 38 && (c.y - r.top - y).abs() < 38 {
                                    sel = i;
                                    wheel(ring, &list, sel);
                                }
                            }
                        }
                    }
                    if age >= 0.0 {
                        age += 0.033;
                        if close > 0.0 {
                            close += 0.033;
                        }
                        let grow = (age * 4.0).min(1.0) * (1.0 - close * 3.0).clamp(0.0, 1.0);
                        portal(px, age, grow, if out { ((age - 0.3) * 1.5).clamp(0.0, 1.0) } else { 0.0 });
                        let to = POINT { x: at.x - P / 2, y: at.y - P / 2 };
                        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                        let _ = UpdateLayeredWindow(gate, None, Some(&to), Some(&SIZE { cx: P, cy: P }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                        let _ = ShowWindow(gate, SW_SHOWNOACTIVATE);
                        // Unload once the card is out and Ctrl and Alt are let go.
                        if out && age > 1.0 && !held(VK_CONTROL) && !held(VK_MENU) {
                            let _ = ShowWindow(gate, SW_HIDE);
                            let _ = SetForegroundWindow(target);
                            paste(gate, &files);
                            files.clear();
                            age = -1.0;
                        }
                        if close > 0.35 {
                            let _ = ShowWindow(gate, SW_HIDE);
                            age = -1.0;
                        }
                    }
                    if let Some((win, mem, _, shake)) = &mut wreck {
                        if *shake > 0 {
                            *shake -= 1;
                            let j = *shake;
                            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
                            let out = GetDC(Some(*win));
                            let _ = BitBlt(out, if j % 2 == 0 { j } else { -j }, 0, sw, sh, Some(*mem), 0, 0, SRCCOPY);
                            ReleaseDC(Some(*win), out);
                        }
                    }
                }
                _ => {
                    DispatchMessageW(&m);
                }
            }
        }
    });
}
