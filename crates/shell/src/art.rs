//! A small anti-aliased renderer for the floating pieces, and what they look like.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Canvas { dc: HDC, px: &'static mut [u32], pub w: i32, pub h: i32 }

impl Canvas {
    pub unsafe fn new(w: i32, h: i32) -> Option<Canvas> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            SelectObject(dc, bmp.into());
            Some(Canvas { dc, px: std::slice::from_raw_parts_mut(bits.cast(), (w * h) as usize), w, h })
        }
    }
    pub fn clear(&mut self) {
        self.px.fill(0);
    }
    /// Lay colour 0xRRGGBB over a pixel with opacity `a`.
    pub fn dot(&mut self, x: i32, y: i32, rgb: u32, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.003 {
            return;
        }
        let (a, p) = (a.min(1.0), &mut self.px[(y * self.w + x) as usize]);
        let mix = |s: u32| (((rgb >> s) & 255) as f32 * a + ((*p >> s) & 255) as f32 * (1.0 - a)) as u32;
        let al = (255.0 * a + (*p >> 24) as f32 * (1.0 - a)) as u32;
        *p = al << 24 | mix(16) << 16 | mix(8) << 8 | mix(0);
    }
    /// A tapered stroke with round ends; `soft` is the width of its edge in pixels.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), r0: f32, r1: f32, rgb: u32, alpha: f32, soft: f32) {
        let m = r0.max(r1) + soft;
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).max(0.001);
        for y in (a.1.min(b.1) - m) as i32..=(a.1.max(b.1) + m) as i32 {
            for x in (a.0.min(b.0) - m) as i32..=(a.0.max(b.0) + m) as i32 {
                let (px, py) = (x as f32 - a.0, y as f32 - a.1);
                let t = ((px * dx + py * dy) / len).clamp(0.0, 1.0);
                let d = (px - dx * t).hypot(py - dy * t) - (r0 + (r1 - r0) * t);
                self.dot(x, y, rgb, alpha * (0.5 - d / soft).clamp(0.0, 1.0));
            }
        }
    }
    pub fn ball(&mut self, x: f32, y: f32, r: f32, rgb: u32, alpha: f32) {
        self.line((x, y), (x, y), r, r, rgb, alpha, 1.2);
    }
    pub fn glow(&mut self, x: f32, y: f32, r: f32, rgb: u32, alpha: f32) {
        self.line((x, y), (x, y), r * 0.4, r * 0.4, rgb, alpha, r * 1.6);
    }
    /// Show on a layered window; `at` of `None` leaves it where it is.
    pub unsafe fn show(&self, win: HWND, at: Option<POINT>) {
        unsafe {
            let size = SIZE { cx: self.w, cy: self.h };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let _ = UpdateLayeredWindow(win, None, at.as_ref().map(|p| p as *const _), Some(&size), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }
}

/// Bold text with a soft shadow; `mask` is a scratch canvas of the same size.
pub unsafe fn words(c: &mut Canvas, mask: &mut Canvas, font: HFONT, s: &str, x: i32, y: i32, rgb: u32) {
    unsafe {
        mask.clear();
        SelectObject(mask.dc, font.into());
        SetBkMode(mask.dc, TRANSPARENT);
        SetTextColor(mask.dc, COLORREF(0x00FF_FFFF));
        let t: Vec<u16> = s.encode_utf16().collect();
        let _ = TextOutW(mask.dc, x, y, &t);
        let _ = GdiFlush();
        for (off, colour, strength) in [(3, 0x1A_0810, 0.8), (0, rgb, 1.0)] {
            for j in 0..c.h {
                for i in 0..c.w {
                    let cover = (mask.px[(j * c.w + i) as usize] & 255) as f32 / 255.0;
                    c.dot(i + off, j + off, colour, cover * strength);
                }
            }
        }
    }
}

fn noise(x: f32, y: f32) -> f32 {
    let h = |i: i32, j: i32| {
        let n = (i.wrapping_mul(374_761_393) ^ j.wrapping_mul(668_265_263)).wrapping_mul(1_274_126_177);
        ((n >> 8) & 1023) as f32 / 1023.0
    };
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let s = |v: f32| v * v * (3.0 - 2.0 * v);
    let (u, v) = (s(x - x.floor()), s(y - y.floor()));
    let a = h(i, j) + (h(i + 1, j) - h(i, j)) * u;
    let b = h(i, j + 1) + (h(i + 1, j + 1) - h(i, j + 1)) * u;
    a + (b - a) * v
}

/// Living flames; `heat` from 0 to 1.
pub fn fire(c: &mut Canvas, t: f32, heat: f32) {
    c.clear();
    for y in 0..c.h {
        let up = (c.h - y) as f32 / c.h as f32;
        for x in 0..c.w {
            let side = (1.0 - ((x as f32 / c.w as f32) * 2.0 - 1.0).powi(2)).max(0.0);
            let (nx, ny) = (x as f32 * 0.045, y as f32 * 0.04 + t * 4.2);
            let n = noise(nx + noise(nx, ny * 0.7) * 1.3, ny) * 0.65 + noise(nx * 2.3, ny * 2.1 + t * 3.0) * 0.35;
            let f = (n * 1.7 + 0.25 - up * (2.3 - heat)) * side;
            if f > 0.05 {
                let rgb = if f > 0.85 { 0xFF_F6D0 } else if f > 0.6 { 0xFF_C83C } else if f > 0.35 { 0xFF_701E } else { 0xC8_1E28 };
                c.dot(x, y, rgb, (f * 1.8).min(0.95) * (up * 8.0).min(1.0));
            }
        }
    }
}

pub fn bonsai(c: &mut Canvas, t: f32, season: u32, grown: f32) {
    c.clear();
    let sway = (t * 0.9).sin() * 1.8;
    let cx = c.w as f32 / 2.0;
    c.glow(cx, 196.0, 30.0, 0, 0.35);
    // Pot with a shine, and moss.
    c.line((cx - 40.0, 180.0), (cx + 40.0, 180.0), 9.0, 9.0, 0x24_4470, 1.0, 1.2);
    c.line((cx - 32.0, 190.0), (cx + 32.0, 190.0), 7.0, 7.0, 0x1B_3358, 1.0, 1.2);
    c.line((cx - 48.0, 171.0), (cx + 48.0, 171.0), 4.0, 4.0, 0x3C_68A0, 1.0, 1.2);
    c.line((cx - 40.0, 169.0), (cx + 6.0, 169.0), 1.0, 0.5, 0xA8_D0FF, 0.7, 1.5);
    for i in 0..11 {
        c.ball(cx - 35.0 + i as f32 * 7.0, 166.0, 4.5 + (i % 3) as f32, if i % 2 == 0 { 0x3F_7A34 } else { 0x5C_9A40 }, 1.0);
    }
    // A winding trunk and limbs, lit from the left.
    let bones: [((f32, f32), (f32, f32), f32, f32); 6] = [((0.0, 165.0), (-12.0, 135.0), 9.0, 7.0), ((-12.0, 135.0), (8.0, 108.0), 7.0, 5.5), ((8.0, 108.0), (-4.0, 78.0), 5.5, 3.0), ((-10.0, 137.0), (-46.0, 118.0), 4.5, 2.0), ((8.0, 108.0), (44.0, 96.0), 4.0, 1.8), ((2.0, 92.0), (28.0, 68.0), 3.0, 1.2)];
    for (a, b, r0, r1) in bones {
        c.line((cx + a.0, a.1), (cx + b.0, b.1), r0, r1, 0x4A_2C22, 1.0, 1.2);
        c.line((cx + a.0 - r0 * 0.4, a.1), (cx + b.0 - r1 * 0.4, b.1), r0 * 0.3, r1 * 0.3, 0x9A_6A4C, 0.8, 2.0);
    }
    let shades: [u32; 3] = match season { 1 => [0x9C_B8D8, 0xD8_E8FA, 0xFF_FFFF], 2 => [0xD8_5C90, 0xFF_8CB8, 0xFF_C8DC], 4 => [0xA8_3418, 0xE8_6A1C, 0xFF_B030], _ => [0x2C_6A34, 0x46_9A3C, 0x86_CC50] };
    let pads = [(-48.0, 110.0, 25.0), (46.0, 89.0, 23.0), (-6.0, 68.0, 31.0), (30.0, 62.0, 19.0)];
    let count = 60 + (grown * 90.0) as i32;
    for (layer, shade) in shades.into_iter().enumerate() {
        for (k, (px, py, r)) in pads.into_iter().enumerate() {
            let r = r * (0.75 + 0.25 * grown);
            for i in 0..count / 3 {
                let seed = (i * 7 + k as i32 * 131 + layer as i32 * 53) as f32;
                let (a, d) = (seed * 2.399, (noise(seed * 0.37, 1.5)).sqrt() * r);
                // Lighter leaves sit higher.
                let x = cx + px + a.cos() * d * 1.25 + sway * (1.0 + layer as f32 * 0.3);
                let y = py + a.sin() * d * 0.55 - layer as f32 * 4.0;
                c.ball(x, y, 2.4 + noise(seed, 3.0) * 2.2, shade, 0.96);
            }
        }
    }
    // Something drifting down.
    for i in 0..7 {
        let f = (t * 0.12 + i as f32 * 0.143).fract();
        let x = cx - 60.0 + i as f32 * 20.0 + (t * 1.4 + i as f32).sin() * 9.0;
        c.ball(x, 70.0 + f * 100.0, 2.2, shades[2], (1.0 - f) * 0.9);
    }
}

/// The saucer in a 140 x 190 frame.
pub fn ufo(c: &mut Canvas, t: f32, beaming: bool, icon: Option<f32>) {
    c.clear();
    if beaming {
        for y in 48..180 {
            let f = (y - 48) as f32 / 132.0;
            let half = 14.0 + f * 40.0;
            for x in (70.0 - half) as i32..=(70.0 + half) as i32 {
                let edge = 1.0 - ((x as f32 - 70.0) / half).abs();
                let band = 0.75 + 0.25 * (y as f32 * 0.25 - t * 12.0).sin();
                c.dot(x, y, 0x8C_FFE8, edge.sqrt() * (1.0 - f) * 0.6 * band);
            }
        }
    }
    if let Some(lift) = icon {
        let y = 148.0 - lift * 92.0;
        c.line((56.0, y - 10.0), (68.0, y - 10.0), 4.0, 4.0, 0xD8_9420, 1.0, 1.2);
        c.line((57.0, y), (83.0, y), 11.0, 11.0, 0xF0_B030, 1.0, 1.2);
        c.line((56.0, y + 3.0), (84.0, y + 3.0), 8.0, 8.0, 0xFF_D45C, 1.0, 1.2);
    }
    c.glow(70.0, 46.0, 26.0, 0x60_F0FF, 0.35);
    // Glass dome with a little pilot.
    c.line((66.0, 26.0), (74.0, 26.0), 19.0, 19.0, 0x66_B8E8, 0.85, 1.4);
    c.ball(70.0, 29.0, 9.0, 0x7C_E070, 1.0);
    c.ball(66.0, 27.0, 2.4, 0x10_1820, 1.0);
    c.ball(74.0, 27.0, 2.4, 0x10_1820, 1.0);
    c.line((58.0, 20.0), (65.0, 11.0), 2.5, 1.5, 0xFF_FFFF, 0.8, 2.0);
    // Hull: stacked bands from shadow to shine.
    for (y, half, r, col) in [(48.0, 40.0, 10.0, 0x4A_4E6C), (43.0, 46.0, 9.0, 0x8C_92B4), (40.0, 42.0, 6.0, 0xBC_C2DC), (36.0, 26.0, 2.5, 0xF0_F4FF)] {
        c.line((70.0 - half, y), (70.0 + half, y), r * 0.8, r * 0.8, col, 1.0, 1.4);
    }
    for i in 0..5 {
        let x = 34.0 + i as f32 * 18.0;
        let col = [0xFF_4C78, 0xFF_E050, 0x50_FFC8][(i + (t * 6.0) as usize) % 3];
        c.glow(x, 47.0, 7.0, col, 0.7);
        c.ball(x, 47.0, 2.8, 0xFF_FFFF, 0.9);
    }
}

static OLD: AtomicUsize = AtomicUsize::new(0);
const BACK: COLORREF = COLORREF(0x0034_2226);

unsafe extern "system" fn dark(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        static BRUSH: AtomicUsize = AtomicUsize::new(0);
        if BRUSH.load(Relaxed) == 0 {
            BRUSH.store(CreateSolidBrush(BACK).0 as usize, Relaxed);
        }
        let brush = HBRUSH(BRUSH.load(Relaxed) as *mut _);
        let dc = HDC(w.0 as *mut _);
        match msg {
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                SetTextColor(dc, COLORREF(0x00F8_ECEE));
                SetBkColor(dc, BACK);
                LRESULT(brush.0 as isize)
            }
            WM_ERASEBKGND => {
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                FillRect(dc, &r, brush);
                LRESULT(1)
            }
            _ => CallWindowProcW(std::mem::transmute::<usize, WNDPROC>(OLD.load(Relaxed)), h, msg, w, l),
        }
    }
}

/// Give a STATIC window and its controls dark colours instead of white.
pub unsafe fn darken(h: HWND) {
    unsafe {
        let old = SetWindowLongPtrW(h, GWLP_WNDPROC, dark as *const () as isize);
        OLD.store(old as usize, Relaxed);
    }
}

/// Windows 10's "show desktop" sliver in the bottom right corner.
pub fn desktop_button() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    std::thread::spawn(|| unsafe {
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // 0x100 lets a STATIC window take clicks.
        let Ok(win) = CreateWindowExW(ex, windows::core::w!("STATIC"), None, WS_POPUP | WINDOW_STYLE(0x100), 0, 0, 0, 0, None, None, None, None) else { return };
        let Some(mut c) = Canvas::new(8, 48) else { return };
        SetTimer(None, 0, 100, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let at = POINT { x: GetSystemMetrics(SM_CXSCREEN) - 8, y: GetSystemMetrics(SM_CYSCREEN) - 48 };
            if m.message == WM_LBUTTONDOWN {
                let key = |vk: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
                SendInput(&[key(VK_LWIN, false), key(VK_D, false), key(VK_D, true), key(VK_LWIN, true)], size_of::<INPUT>() as i32);
            } else if m.message == WM_TIMER {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let hover = p.x >= at.x && p.y >= at.y;
                c.clear();
                for y in 0..48 {
                    for x in 0..8 {
                        // A thin divider, and a light wash under the mouse. Never fully clear, so it takes clicks.
                        c.dot(x, y, 0x00FF_FFFF, if x == 0 { 0.45 } else if hover { 0.22 } else { 0.02 });
                    }
                }
                let _ = SetWindowPos(win, Some(HWND_TOPMOST), at.x, at.y, 8, 48, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                c.show(win, Some(at));
            }
            DispatchMessageW(&m);
        }
    });
}

/// The Windows 10 "show desktop" sliver in the bottom right corner.
pub fn desktop_button() {
    std::thread::spawn(|| unsafe {
        use windows::core::w;
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // 0x100 lets a STATIC window take clicks.
        let Ok(win) = CreateWindowExW(ex, w!("STATIC"), None, WS_POPUP | WINDOW_STYLE(0x100), 0, 0, 0, 0, None, None, None, None) else { return };
        let Some(mut c) = Canvas::new(10, 48) else { return };
        SetTimer(None, 0, 120, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_LBUTTONDOWN {
                // Win + D, what the real button does.
                let key = |vk: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
                SendInput(&[key(VK_LWIN, false), key(VK_D, false), key(VK_D, true), key(VK_LWIN, true)], size_of::<INPUT>() as i32);
            } else if m.message == WM_TIMER {
                let at = POINT { x: GetSystemMetrics(SM_CXSCREEN) - 10, y: GetSystemMetrics(SM_CYSCREEN) - 48 };
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let hover = p.x >= at.x && p.y >= at.y;
                c.clear();
                for y in 0..48 {
                    for x in 0..10 {
                        c.dot(x, y, 0xFFFFFF, if x == 0 { 0.45 } else if hover { 0.22 } else { 0.02 });
                    }
                }
                let _ = SetWindowPos(win, Some(HWND_TOPMOST), at.x, at.y, 10, 48, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                c.show(win, Some(at));
            }
            DispatchMessageW(&m);
        }
    });
}

/// The Windows 10 "show desktop" sliver in the bottom right corner.
pub fn desktop_button() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    std::thread::spawn(|| unsafe {
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // 0x100 is SS_NOTIFY, so that the STATIC window takes clicks.
        let Ok(win) = CreateWindowExW(ex, windows::core::w!("STATIC"), None, WS_POPUP | WINDOW_STYLE(0x100), 0, 0, 0, 0, None, None, None, None) else { return };
        let Some(mut c) = Canvas::new(10, 48) else { return };
        SetTimer(None, 0, 120, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let at = POINT { x: GetSystemMetrics(SM_CXSCREEN) - 10, y: GetSystemMetrics(SM_CYSCREEN) - 48 };
            if m.message == WM_LBUTTONDOWN {
                let key = |vk: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
                SendInput(&[key(VK_LWIN, false), key(VK_D, false), key(VK_D, true), key(VK_LWIN, true)], size_of::<INPUT>() as i32);
            } else if m.message == WM_TIMER {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let hover = p.x >= at.x && p.y >= at.y;
                c.clear();
                for y in 0..48 {
                    for x in 0..10 {
                        c.dot(x, y, 0xFFFFFF, if x == 0 { 0.45 } else if hover { 0.22 } else { 0.02 });
                    }
                }
                let _ = SetWindowPos(win, Some(HWND_TOPMOST), at.x, at.y, 10, 48, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                c.show(win, Some(at));
            }
            DispatchMessageW(&m);
        }
    });
}
