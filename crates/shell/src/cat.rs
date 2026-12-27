//! A white Persian tom who lives above the bar. Click to pet, drag to move.
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// 0 is off, otherwise the size in percent.
pub static SIZE: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, PartialEq)]
enum Do { Sit, Walk, Sleep, Lick, Stretch, Yarn, Loaf, Watch, Hunt, Knock, Zoom, Eat, Bed, Jump, Dance, Wave, Yawn, Sneeze, Butterfly, Spin, Shiver }

struct Cat {
    dc: HDC, bits: *mut u32, w: i32, h: i32, k: f32, flip: bool,
    x: f32, y: f32, doing: Do, t: f32, left: f32, seed: u32,
    blink: f32, ear: f32, tail: f32, wag: f32, pet: f32, typing: f32,
    mouse: POINT, input: u32, since: Instant,
}
thread_local!(static CAT: RefCell<Option<Cat>> = const { RefCell::new(None) });

const FUR: u32 = 0xFBFAF7;
const SHADE: u32 = 0xE4E1EA;
const LINE: u32 = 0xB9B5C6;
const PINK: u32 = 0xF4A0B5;

impl Cat {
    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed % 10_000) as f32 / 10_000.0
    }
    fn put(&mut self, x: i32, y: i32, c: u32, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.0 {
            return;
        }
        let x = if self.flip { self.w - 1 - x } else { x };
        unsafe {
            let p = self.bits.add((y * self.w + x) as usize);
            let (old, a) = (*p, a.min(1.0));
            let mix = |s: u32| (((c >> s) & 255) as f32 * a + ((old >> s) & 255) as f32 * (1.0 - a)) as u32;
            let alpha = (255.0 * a + (old >> 24) as f32 * (1.0 - a)) as u32;
            *p = alpha << 24 | mix(16) << 16 | mix(8) << 8 | mix(0);
        }
    }
    /// An ellipse; `fur` is how ragged its edge is.
    fn oval(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: u32, fur: f32) {
        let k = self.k;
        let (cx, cy, rx, ry) = (cx * k, cy * k, rx.max(0.3) * k, ry.max(0.3) * k);
        for y in (cy - ry - 4.0) as i32..=(cy + ry + 4.0) as i32 {
            for x in (cx - rx - 4.0) as i32..=(cx + rx + 4.0) as i32 {
                let (dx, dy) = ((x as f32 - cx) / rx, (y as f32 - cy) / ry);
                let edge = 1.0 + fur * (dy.atan2(dx) * 27.0).sin();
                let inside = (edge - (dx * dx + dy * dy).sqrt()) * rx.min(ry);
                self.put(x, y, c, inside + 0.5);
            }
        }
    }
    /// A fluffy part: outline, fur, and a soft light on top.
    fn fluff(&mut self, x: f32, y: f32, rx: f32, ry: f32) {
        self.oval(x, y, rx + 1.5, ry + 1.5, LINE, 0.035);
        self.oval(x, y, rx, ry, SHADE, 0.035);
        self.oval(x - 1.0, y - ry * 0.12, rx * 0.91, ry * 0.85, FUR, 0.03);
    }
    fn line(&mut self, a: (f32, f32), b: (f32, f32), r: f32, c: u32) {
        let n = ((b.0 - a.0).hypot(b.1 - a.1) / (r * 0.5).max(0.6)) as i32 + 1;
        for i in 0..=n {
            let f = i as f32 / n as f32;
            self.oval(a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f, r, r, c, 0.0);
        }
    }

    fn draw(&mut self) {
        unsafe { std::ptr::write_bytes(self.bits, 0, (self.w * self.h) as usize) };
        let (t, d) = (self.t, self.doing);
        let asleep = d == Do::Sleep;
        let low = if asleep || d == Do::Loaf { 16.0 } else { 0.0 };
        let breath = (t * if asleep { 1.6 } else { 3.0 }).sin() * 1.4;
        let walk = if matches!(d, Do::Walk | Do::Hunt) { t * 9.0 } else { 0.0 };
        let stretch = if d == Do::Stretch { (t * 1.6).sin().abs() * 16.0 } else { 0.0 };
        // Tail: a chain of puffs.
        for i in 0..14 {
            let f = i as f32 / 13.0;
            let sway = (t * self.wag + self.tail + f * 3.0).sin() * 14.0 * f;
            let (x, y) = (58.0 - f * 38.0 + sway * 0.4, 138.0 + low * 0.5 - f * f * if asleep { 4.0 } else { 62.0 } + sway * 0.3);
            self.fluff(x, y, 13.0 - f * 3.0, 13.0 - f * 3.0);
        }
        // Body and paws.
        self.fluff(86.0 - stretch * 0.4, 122.0 + low * 0.6 - stretch * 0.5, 46.0 + stretch * 0.5, 34.0 + breath - low * 0.3);
        if low == 0.0 {
            for (i, x) in [62.0, 82.0, 108.0, 126.0].into_iter().enumerate() {
                let step = if walk > 0.0 { (walk + i as f32 * 1.7).sin() * 7.0 } else { 0.0 };
                let reach = if i == 3 && d == Do::Lick { -38.0 - (t * 8.0).sin() * 5.0 } else if i >= 2 { stretch } else { 0.0 };
                self.fluff(x + step + reach.max(0.0), 154.0 - step.max(0.0) * 0.6 + reach.min(0.0), 10.0, 11.0);
            }
        }
        // Head.
        let bob = if d == Do::Lick { (t * 8.0).sin() * 4.0 } else { breath * 0.5 };
        let (hx, hy) = (128.0 + stretch * 0.5, 88.0 + low * 1.9 + bob + stretch + if d == Do::Hunt { 18.0 } else { 0.0 });
        for s in [-1.0f32, 1.0] {
            let twitch = if self.ear > 0.0 && s > 0.0 { (t * 30.0).sin() * 3.0 } else { 0.0 };
            for i in 0..10 {
                let f = i as f32 / 9.0;
                let (x, y) = (hx + s * (22.0 + f * 9.0) + twitch * f, hy - 20.0 - f * 19.0);
                self.oval(x, y, 11.0 - f * 9.0, 11.0 - f * 9.0, FUR, 0.0);
                if i < 7 {
                    self.oval(x, y + 2.0, 6.0 - f * 5.0, 6.0 - f * 5.0, PINK, 0.0);
                }
            }
        }
        self.fluff(hx, hy, 39.0, 32.0);
        // Cheek ruffs.
        self.fluff(hx - 19.0, hy + 13.0, 20.0, 15.0);
        self.fluff(hx + 19.0, hy + 13.0, 20.0, 15.0);
        self.oval(hx, hy + 9.0, 27.0, 18.0, FUR, 0.0);
        // Eyes follow the mouse.
        let face = if self.flip { self.w as f32 / self.k - hx } else { hx };
        let (mx, my) = ((self.mouse.x as f32 - self.x) / self.k - face, (self.mouse.y as f32 - self.y) / self.k - hy);
        let far = mx.hypot(my).max(1.0);
        let (lx, ly) = (mx / far * 2.5 * if self.flip { -1.0 } else { 1.0 }, my / far * 2.0);
        for s in [-1.0f32, 1.0] {
            let (ex, ey) = (hx + s * 14.0, hy - 2.0);
            if asleep || self.pet > 0.0 || self.blink > 0.0 {
                let up = if self.pet > 0.0 { -3.0 } else { 3.0 };
                self.line((ex - 6.0, ey), (ex, ey + up), 1.1, 0x5A5468);
                self.line((ex, ey + up), (ex + 6.0, ey), 1.1, 0x5A5468);
            } else {
                let wide = if d == Do::Hunt || d == Do::Yarn { 5.0 } else { 3.0 };
                self.oval(ex, ey, 8.0, 8.5, 0x4A4458, 0.0);
                self.oval(ex, ey, 6.8, 7.3, 0x5BB8E8, 0.0);
                self.oval(ex + lx, ey + ly, wide, 5.6, 0x15121C, 0.0);
                self.oval(ex + lx - 2.0, ey + ly - 2.5, 2.0, 2.0, 0xFFFFFF, 0.0);
            }
        }
        // Flat Persian nose, mouth, whiskers.
        self.oval(hx, hy + 8.0, 5.0, 3.4, PINK, 0.0);
        self.line((hx, hy + 11.0), (hx, hy + 14.0), 0.7, LINE);
        self.line((hx, hy + 14.0), (hx - 5.0, hy + 17.0), 0.7, LINE);
        self.line((hx, hy + 14.0), (hx + 5.0, hy + 17.0), 0.7, LINE);
        if d == Do::Lick {
            self.oval(hx, hy + 20.0, 3.5, 3.0 + (t * 8.0).sin() * 2.0, PINK, 0.0);
        }
        for s in [-1.0f32, 1.0] {
            for i in [-1.0f32, 0.0, 1.0] {
                self.line((hx + s * 16.0, hy + 11.0 + i * 2.0), (hx + s * 48.0, hy + 9.0 + i * 8.0 + (t * 2.0).sin()), 0.45, LINE);
            }
        }
        if d == Do::Wave {
            self.oval(158.0 + (t * 8.0).sin() * 8.0, 92.0, 10.0, 12.0, FUR, 0.05);
            self.oval(158.0 + (t * 8.0).sin() * 8.0, 94.0, 4.0, 5.0, PINK, 0.0);
        }
        if d == Do::Yawn || d == Do::Sneeze {
            let open = (t * 2.5).sin().max(0.0);
            self.oval(130.0, hy + 16.0, 3.0 + open * 6.0, 2.0 + open * 8.0, 0xC2506E, 0.0);
            if d == Do::Sneeze && open > 0.8 {
                for i in 0..7 {
                    self.oval(160.0 + i as f32 * 5.0, hy + 6.0 + (i as f32 * 2.3).sin() * 14.0, 2.0, 2.0, 0xBFE4FF, 0.0);
                }
            }
        }
        if d == Do::Butterfly {
            let (bx, by) = (150.0 + (t * 1.7).sin() * 34.0, 46.0 + (t * 2.9).sin() * 22.0);
            let flap = 3.0 + (t * 18.0).sin().abs() * 6.0;
            self.oval(bx - flap, by, flap, 7.0, 0xFFA040, 0.0);
            self.oval(bx + flap, by, flap, 7.0, 0xFFA040, 0.0);
            self.oval(bx, by, 1.5, 7.0, 0x302020, 0.0);
        }
        if d == Do::Knock {
            // A desktop crime: he paws an icon off its perch, then stares.
            let f = (t * 0.45).fract();
            let paw = if f < 0.45 { (t * 9.0).sin().abs() * 10.0 } else { 0.0 };
            let (ix, iy) = if f < 0.45 { (178.0, 116.0) } else { (178.0 + (f - 0.45) * 30.0, 116.0 + (f - 0.45) * 100.0) };
            self.oval(ix - 5.0, iy - 9.0, 6.0, 4.0, 0xF0A830, 0.0);
            self.oval(ix, iy, 12.0, 9.0, 0xFFD060, 0.0);
            self.oval(152.0 + paw, 122.0, 10.0, 7.0, FUR, 0.05);
        }
        if d == Do::Eat {
            self.oval(166.0, 156.0, 24.0, 9.0, 0x4C8CE0, 0.0);
            for i in 0..5 {
                self.oval(154.0 + i as f32 * 6.0, 150.0 - (i % 2) as f32 * 3.0 + (t * 12.0).sin(), 4.0, 3.0, 0x9A5A2C, 0.0);
            }
        }
        if d == Do::Bed {
            self.oval(100.0, 163.0, 86.0, 10.0, 0x8A5AC8, 0.04);
            self.oval(100.0, 159.0, 70.0, 5.0, 0xB48AE8, 0.0);
        }
        if d == Do::Yarn {
            let (bx, by) = (164.0 + (t * 4.0).sin() * 12.0, 152.0);
            self.oval(bx, by, 12.0, 12.0, 0xD9457A, 0.0);
            for i in [-5.0f32, 0.0, 5.0] {
                self.line((bx - 9.0, by + i + (t * 4.0).cos() * 3.0), (bx + 9.0, by - i), 0.8, 0xFF8FB0);
            }
        }
        // Floating hearts when petted, z's when asleep.
        for i in 0..3 {
            let f = (t * 0.6 + i as f32 * 0.33).fract();
            let (x, y) = (146.0 + f * 24.0, hy - 36.0 - f * 34.0);
            if self.pet > 0.0 {
                self.oval(x - 3.0, y, 4.0, 4.0, 0xFF5C8A, 0.0);
                self.oval(x + 3.0, y, 4.0, 4.0, 0xFF5C8A, 0.0);
                self.line((x, y + 1.0), (x, y + 6.0), 2.2, 0xFF5C8A);
            } else if asleep {
                let s = 3.0 + f * 4.0;
                self.line((x - s, y - s), (x + s, y - s), 1.0, 0xA9C8FF);
                self.line((x + s, y - s), (x - s, y + s), 1.0, 0xA9C8FF);
                self.line((x - s, y + s), (x + s, y + s), 1.0, 0xA9C8FF);
            }
        }
    }

    /// Pick what to do next, going by what the person is doing.
    fn choose(&mut self, idle: f32, watching: bool) {
        let r = self.rand();
        self.doing = if idle > 90.0 {
            Do::Sleep
        } else if watching {
            if r < 0.7 { Do::Watch } else { Do::Loaf }
        } else if self.typing > 4.0 {
            if r < 0.5 { Do::Loaf } else { Do::Sit }
        } else {
            [Do::Sit, Do::Walk, Do::Walk, Do::Lick, Do::Stretch, Do::Yarn, Do::Loaf, Do::Knock, Do::Zoom, Do::Jump, Do::Dance, Do::Wave, Do::Yawn, Do::Sneeze, Do::Butterfly, Do::Spin, Do::Shiver][(r * 16.99) as usize]
        };
        self.left = if self.doing == Do::Stretch { 2.0 } else { 3.0 + self.rand() * 7.0 };
        if matches!(self.doing, Do::Walk | Do::Zoom) {
            self.flip = self.rand() < 0.5;
        }
        self.wag = 1.0 + self.rand() * 4.0;
        self.tail = self.rand() * 6.0;
    }
}

fn tick(win: HWND) {
    CAT.with_borrow_mut(|c| unsafe {
        let Some(c) = c else { return };
        let size = SIZE.load(Relaxed);
        let front = GetForegroundWindow();
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let mut r = RECT::default();
        let mut class = [0u16; 32];
        let n = GetClassNameW(front, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        let _ = GetWindowRect(front, &mut r);
        let full = r.right - r.left >= sw && r.bottom - r.top >= sh && class != "Progman" && class != "WorkerW";
        if size == 0 || full {
            let _ = ShowWindow(win, SW_HIDE);
            return;
        }
        let k = size as f32 / 100.0 * 0.8;
        let (w, h) = ((200.0 * k) as i32, (170.0 * k) as i32);
        if w != c.w {
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
            let _ = DeleteObject(SelectObject(c.dc, bmp.into()));
            c.y += (c.h - h) as f32;
            (c.bits, c.w, c.h, c.k) = (bits.cast(), w, h, k);
        }
        let dt = 0.04;
        c.t += dt;
        c.left -= dt;
        c.blink = if c.blink > -3.0 { c.blink - dt } else { 0.15 + c.rand() * 0.1 };
        c.ear = if c.ear > -5.0 { c.ear - dt } else { c.rand() };
        c.pet -= dt;
        c.typing *= 0.99;
        let mut mouse = POINT::default();
        let _ = GetCursorPos(&mut mouse);
        let speed = ((mouse.x - c.mouse.x) as f32).hypot((mouse.y - c.mouse.y) as f32);
        c.mouse = mouse;
        let mut last = LASTINPUTINFO { cbSize: 8, dwTime: 0 };
        let _ = GetLastInputInfo(&mut last);
        if last.dwTime != c.input {
            c.input = last.dwTime;
            c.since = Instant::now();
            if speed == 0.0 {
                c.typing += 0.4;
            }
            if c.doing == Do::Sleep {
                (c.doing, c.left) = (Do::Stretch, 2.0);
            }
        }
        let mut title = [0u16; 200];
        let n = GetWindowTextW(front, &mut title) as usize;
        let title = String::from_utf16_lossy(&title[..n]);
        let watching = ["YouTube", "Netflix", "VLC", "Twitch"].iter().any(|s| title.contains(s));
        let near = ((mouse.x as f32 - c.x - w as f32 / 2.0).abs()) < 350.0;
        if speed > 60.0 && near && c.doing != Do::Sleep {
            (c.doing, c.left) = (Do::Hunt, 1.6);
        }
        if c.left <= 0.0 {
            c.choose(c.since.elapsed().as_secs_f32(), watching);
        }
        if c.doing == Do::Hunt {
            c.flip = (mouse.x as f32) < c.x + w as f32 / 2.0;
        }
        let pace = match c.doing { Do::Walk => 1.6, Do::Hunt => 3.5, Do::Zoom => 9.0, _ => 0.0 };
        c.x += if c.flip { -pace } else { pace };
        if c.x < 0.0 || c.x > (sw - w) as f32 {
            c.x = c.x.clamp(0.0, (sw - w) as f32);
            c.flip = !c.flip;
        }
        if c.doing == Do::Spin && (c.t * 25.0) as i32 % 6 == 0 {
            c.flip = !c.flip;
        }
        let (dx, dy) = match c.doing {
            Do::Jump => (0.0, -(c.t * 6.0).sin().abs() * 46.0 * k),
            Do::Dance => ((c.t * 7.0).sin() * 14.0 * k, -(c.t * 14.0).sin().abs() * 8.0 * k),
            Do::Shiver => ((c.t * 70.0).sin() * 2.5, 0.0),
            _ => (0.0, 0.0),
        };
        c.draw();
        let at = POINT { x: (c.x + dx) as i32, y: (c.y + dy) as i32 };
        let size = SIZE { cx: w, cy: h };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
        let _ = UpdateLayeredWindow(win, None, Some(&at), Some(&size), Some(c.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
    });
}

unsafe extern "system" fn proc(win: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            // The whole cat is a handle to drag him by.
            WM_NCHITTEST => return LRESULT(HTCAPTION as isize),
            WM_NCLBUTTONDOWN => CAT.with_borrow_mut(|c| {
                if let Some(c) = c {
                    (c.pet, c.doing, c.left) = (3.0, Do::Sit, 3.0);
                }
            }),
            WM_EXITSIZEMOVE => {
                let mut r = RECT::default();
                let _ = GetWindowRect(win, &mut r);
                // Borrowed already when the move is our own.
                CAT.with(|c| {
                    if let Ok(mut c) = c.try_borrow_mut() {
                        if let Some(c) = c.as_mut() {
                            (c.x, c.y) = (r.left as f32, r.top as f32);
                        }
                    }
                });
            }
            // Right-click: yarn, then food, then his bed.
            WM_NCRBUTTONDOWN => CAT.with_borrow_mut(|c| {
                static TOY: AtomicU32 = AtomicU32::new(0);
                if let Some(c) = c {
                    (c.doing, c.left) = match TOY.fetch_add(1, Relaxed) % 3 {
                        0 => (Do::Yarn, 8.0),
                        1 => (Do::Eat, 8.0),
                        _ => (Do::Bed, 30.0),
                    };
                }
            }),
            WM_TIMER => tick(win),
            _ => {}
        }
        DefWindowProcW(win, msg, w, l)
    }
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: w!("SmoothCat"), ..Default::default() };
        RegisterClassW(&class);
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(win) = CreateWindowExW(ex, w!("SmoothCat"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(module.into()), None) else { return };
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        CAT.set(Some(Cat {
            dc: CreateCompatibleDC(None), bits: std::ptr::null_mut(), w: 0, h: 0, k: 1.0, flip: true,
            x: sw as f32 * 0.75, y: (sh - 50) as f32, doing: Do::Sit, t: 0.0, left: 3.0, seed: 0x9E37_79B9,
            blink: 0.0, ear: 0.0, tail: 0.0, wag: 2.0, pet: 0.0, typing: 0.0,
            mouse: POINT::default(), input: 0, since: Instant::now(),
        }));
        SetTimer(Some(win), 1, 40, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
    });
}
