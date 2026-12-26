//! A white Persian tom who lives above the bar. Drag him; right-click to throw yarn.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static ON: AtomicBool = AtomicBool::new(false);
pub static SIZE: AtomicU32 = AtomicU32::new(100);
const MW: i32 = 300;
const MH: i32 = 240;

#[derive(Clone, Copy, PartialEq)]
enum Do { Sit, Walk, Sleep, Lick, Stretch, Loaf, Pounce, Chase, Knead, Held, Purr }

struct Art<'a> { px: &'a mut [u32], k: f32, flip: bool }
impl Art<'_> {
    /// A soft-edged ellipse in a 200x160 space; `fur` makes the rim shaggy.
    fn oval(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, col: u32, fur: f32) {
        let cx = if self.flip { 200.0 - cx } else { cx };
        let (cx, cy, rx, ry) = (cx * self.k, cy * self.k, rx * self.k, ry * self.k);
        for y in ((cy - ry - 4.0) as i32).max(0)..((cy + ry + 5.0) as i32).min(MH) {
            for x in ((cx - rx - 4.0) as i32).max(0)..((cx + rx + 5.0) as i32).min(MW) {
                let (dx, dy) = ((x as f32 - cx) / rx, (y as f32 - cy) / ry);
                let tuft = 1.0 + fur * (dy.atan2(dx) * 23.0).sin().abs();
                let a = ((tuft - (dx * dx + dy * dy).sqrt()) * rx.min(ry) + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    let p = &mut self.px[(y * MW + x) as usize];
                    let mix = |s: u32| (((col >> s) & 255) as f32 * a + ((*p >> s) & 255) as f32 * (1.0 - a)) as u32;
                    let al = (255.0 * a + (*p >> 24) as f32 * (1.0 - a)) as u32;
                    *p = al << 24 | mix(16) << 16 | mix(8) << 8 | mix(0);
                }
            }
        }
    }
    /// Fur: a grey rim under a white body.
    fn fluff(&mut self, cx: f32, cy: f32, rx: f32, ry: f32) {
        self.oval(cx, cy, rx + 1.6, ry + 1.6, 0xB9BCC8, 0.07);
        self.oval(cx, cy, rx, ry, 0xFBFAF8, 0.07);
    }
}

/// `a` holds his traits for this mood: tail speed, tail swing, head tilt, ear twitch.
fn draw(art: &mut Art, d: Do, t: f32, a: [f32; 4], look: (f32, f32), ball: Option<(f32, f32)>) {
    let breathe = (t * if d == Do::Sleep { 1.6 } else { 3.0 }).sin() * 1.5;
    let low = matches!(d, Do::Sleep | Do::Loaf | Do::Pounce);
    let (bx, by) = (88.0, if low { 128.0 } else { 116.0 });
    // Tail: a chain of puffs that sways.
    for i in 0..14 {
        let f = i as f32 / 13.0;
        let sway = (t * a[0] - f * 3.0).sin() * a[1] * f;
        let up = if low { 6.0 * f } else { 62.0 * f };
        art.fluff(bx - 34.0 - 28.0 * (f * 3.0).sin() + sway, by + 18.0 - up, 9.0 + 5.0 * (f * 3.1).sin(), 9.0 + 4.0 * f);
    }
    let long = if d == Do::Stretch { 10.0 * (t * 2.0).sin().abs() } else { 0.0 };
    art.fluff(bx, by, 40.0 + long, if low { 27.0 } else { 33.0 } + breathe - long * 0.6);
    // Paws.
    for (i, x) in [62.0f32, 84.0, 106.0, 124.0].into_iter().enumerate() {
        let step = match d {
            Do::Walk | Do::Chase => (t * 11.0 + i as f32 * 1.7).sin().max(0.0) * 7.0,
            Do::Knead if i > 1 => (t * 7.0 + i as f32 * 3.1).sin().max(0.0) * 8.0,
            _ => 0.0,
        };
        art.fluff(x + long, 147.0 - step, 11.0, 8.0);
    }
    // Head.
    let lick = if d == Do::Lick { (t * 9.0).sin() * 4.0 } else { 0.0 };
    let hx = 130.0 + long + a[2] * (t * 0.7).sin();
    let hy = match d { Do::Sleep => 124.0, Do::Loaf | Do::Pounce => 100.0, Do::Lick => 100.0 + lick, _ => 78.0 } + breathe;
    let twitch = if (t * a[3]).sin() > 0.96 { 4.0 } else { 0.0 };
    for (side, tw) in [(-1.0f32, twitch), (1.0, 0.0)] {
        for i in 0..5 {
            let f = i as f32 / 4.0;
            art.fluff(hx + side * (22.0 + 8.0 * f + tw * f), hy - 18.0 - 15.0 * f, 11.0 - 8.0 * f, 11.0 - 6.0 * f);
        }
        art.oval(hx + side * 27.0, hy - 27.0, 5.0, 7.0, 0xF4A9BC, 0.0);
    }
    art.fluff(hx, hy, 35.0, 30.0);
    let shut = matches!(d, Do::Sleep | Do::Lick | Do::Purr) || (t * 0.9 + a[3]).sin() > 0.985;
    for side in [-1.0f32, 1.0] {
        let ex = hx + side * 14.0;
        if shut {
            art.oval(ex, hy - 3.0, 7.0, 1.6, 0x565A66, 0.0);
        } else {
            art.oval(ex, hy - 4.0, 8.0, 8.5, 0x3C4350, 0.0);
            art.oval(ex, hy - 4.0, 6.8, 7.3, 0x58B4E8, 0.0);
            art.oval(ex + look.0 * 2.5, hy - 4.0 + look.1 * 2.5, if d == Do::Pounce { 5.0 } else { 2.6 }, 5.5, 0x14161C, 0.0);
            art.oval(ex + look.0 * 2.5 - 2.0, hy - 7.0, 1.8, 1.8, 0xFFFFFF, 0.0);
        }
        // Cheeks and whiskers.
        art.oval(hx + side * 8.0, hy + 11.0, 10.0, 8.0, 0xFFFFFF, 0.05);
        for w in [-3.0f32, 2.0] {
            art.oval(hx + side * 32.0, hy + 10.0 + w, 13.0, 0.7, 0xA8ACB8, 0.0);
        }
    }
    art.oval(hx, hy + 6.0, 4.6, 3.2, 0xF2869F, 0.0);
    if d == Do::Lick { art.oval(hx, hy + 17.0, 4.0, 5.0, 0xF2869F, 0.0); }
    let rise = (t * 0.6).fract();
    if d == Do::Purr {
        for s in [-4.0f32, 4.0] { art.oval(166.0 + s, 50.0 - rise * 30.0, 5.5, 5.5, 0xF2627F, 0.0); }
        art.oval(166.0, 55.0 - rise * 30.0, 5.5, 6.5, 0xF2627F, 0.0);
    }
    if d == Do::Sleep {
        for i in 0..3 { let f = (rise + i as f32 * 0.33).fract(); art.oval(165.0 + f * 22.0, 92.0 - f * 50.0, 2.0 + f * 4.0, 2.0 + f * 4.0, 0x9FB8FF, 0.0); }
    }
    if let Some((x, y)) = ball {
        art.oval(x, y, 13.0, 13.0, 0xD9486E, 0.04);
        for r in [3.0f32, 8.0] { art.oval(x, y - r + 5.0, 11.0, 1.2, 0xF59AB0, 0.0); }
    }
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // 0x100 is SS_NOTIFY: without it a STATIC window lets every click through.
        let Ok(win) = CreateWindowExW(ex, w!("STATIC"), None, WS_POPUP | WINDOW_STYLE(0x100), 0, 0, 0, 0, None, None, None, None) else { return };
        let dc = CreateCompatibleDC(None);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: MW, biHeight: -MH, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
        SelectObject(dc, bmp.into());
        let px = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (MW * MH) as usize);
        SetTimer(None, 0, 33, None);
        let mut seed = 0x2545_F491u32;
        let mut rnd = move || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; (seed % 10_000) as f32 / 10_000.0 };
        let (mut d, mut t, mut left, mut a) = (Do::Sit, 0.0f32, 3.0f32, [2.0f32, 14.0, 3.0, 1.3]);
        let (mut x, mut y, mut vx, mut vy) = (200.0f32, -1.0f32, 1.0f32, 0.0f32);
        let (mut ball, mut idle, mut last, mut mouse): (Option<(f32, f32, f32)>, f32, u32, POINT) = (None, 0.0, 0, POINT::default());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            match m.message {
                WM_LBUTTONDOWN => d = Do::Held,
                WM_RBUTTONDOWN => { ball = Some((x + 100.0, -40.0, if rnd() < 0.5 { -9.0 } else { 9.0 })); d = Do::Chase; left = 9.0; }
                WM_TIMER => {
                    let k = SIZE.load(Relaxed).clamp(50, 150) as f32 / 100.0;
                    let (w, h) = ((200.0 * k) as i32, (160.0 * k) as i32);
                    let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN) as f32, GetSystemMetrics(SM_CYSCREEN) as f32);
                    let floor = sh - 50.0 - h as f32;
                    let front = GetForegroundWindow();
                    let mut r = RECT::default();
                    let _ = GetWindowRect(front, &mut r);
                    let mut name = [0u16; 16];
                    let n = GetClassNameW(front, &mut name) as usize;
                    let full = (r.right - r.left) as f32 >= sw && (r.bottom - r.top) as f32 >= sh && !matches!(String::from_utf16_lossy(&name[..n]).as_str(), "Progman" | "WorkerW");
                    if !ON.load(Relaxed) || full { let _ = ShowWindow(win, SW_HIDE); continue; }
                    let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
                    if y < 0.0 { y = floor; }
                    t += 0.033;
                    left -= 0.033;
                    // What are you up to?
                    let mut c = POINT::default();
                    let _ = GetCursorPos(&mut c);
                    let mut li = LASTINPUTINFO { cbSize: 8, dwTime: 0 };
                    let _ = GetLastInputInfo(&mut li);
                    let moved = c != mouse;
                    let typing = li.dwTime != last && !moved;
                    idle = if li.dwTime == last { idle + 0.033 } else { 0.0 };
                    (last, mouse) = (li.dwTime, c);
                    let (mx, my) = (x + w as f32 * 0.65, y + h as f32 * 0.5);
                    let (dx, dy) = (c.x as f32 - mx, c.y as f32 - my);
                    let near = dx.hypot(dy) < 70.0 * k;
                    if d == Do::Held {
                        (x, y, vy) = (c.x as f32 - w as f32 / 2.0, c.y as f32 - h as f32 / 3.0, 0.0);
                        if GetAsyncKeyState(VK_LBUTTON.0 as i32) >= 0 { d = Do::Sit; left = 2.0; }
                    } else if y < floor {
                        vy += 2.2;
                        y = (y + vy).min(floor);
                    } else {
                        y = floor;
                        let busy = matches!(d, Do::Chase | Do::Pounce);
                        let want = if idle > 60.0 { Some(Do::Sleep) }
                            else if busy { None }
                            else if near && moved { Some(Do::Purr) }
                            else if typing && d != Do::Walk && rnd() < 0.08 { Some(Do::Knead) }
                            else if moved && dx.abs() < 260.0 && dy > -120.0 && rnd() < 0.006 { Some(Do::Pounce) }
                            else if d == Do::Sleep { Some(Do::Stretch) }
                            else { None };
                        if let Some(next) = want.filter(|n| *n != d) { d = next; left = 2.0 + rnd() * 3.0; }
                        if left <= 0.0 {
                            d = [Do::Sit, Do::Walk, Do::Walk, Do::Lick, Do::Loaf, Do::Stretch, Do::Sit][(rnd() * 6.99) as usize];
                            left = 2.0 + rnd() * 7.0;
                            a = [1.0 + rnd() * 4.0, 6.0 + rnd() * 18.0, rnd() * 6.0, 0.7 + rnd() * 2.0];
                            if rnd() < 0.5 { vx = -vx; }
                        }
                    }
                    if let Some((bx, by, bv)) = &mut ball {
                        *bx += *bv;
                        *by = (*by + 7.0).min(sh - 64.0);
                        if *bx < 14.0 || *bx > sw - 14.0 { *bv = -*bv; }
                        *bv *= 0.985;
                        vx = if *bx > x + w as f32 / 2.0 { 1.0 } else { -1.0 };
                        if d != Do::Chase || left <= 0.0 { ball = None; }
                    }
                    match d {
                        Do::Walk => x += vx * 1.6,
                        Do::Chase => if ball.is_some_and(|b| (b.0 - x - w as f32 / 2.0).abs() > 50.0 * k) { x += vx * 5.0 },
                        Do::Pounce => if left < 1.0 { x += dx.signum() * 7.0; if left < 0.5 { d = Do::Sit; left = 3.0; } },
                        _ => {}
                    }
                    if x < 0.0 { vx = 1.0; } else if x > sw - w as f32 { vx = -1.0; }
                    x = x.clamp(0.0, sw - w as f32);
                    let flip = if matches!(d, Do::Walk | Do::Chase) { vx < 0.0 } else { dx < 0.0 };
                    let size = windows::Win32::Foundation::SIZE { cx: w, cy: h };
                    px.fill(0);
                    let lx = (dx / 200.0).clamp(-1.0, 1.0) * if flip { -1.0 } else { 1.0 };
                    // The yarn is drawn in its own small patch so it can leave his side.
                    let inside = ball.map(|b| ((b.0 - x) / k, (b.1 - y) / k)).map(|(bx, by)| (if flip { 200.0 - bx } else { bx }, by));
                    draw(&mut Art { px: &mut *px, k, flip }, d, t, a, (lx, (dy / 200.0).clamp(-1.0, 1.0)), inside);
                    let to = POINT { x: x as i32, y: y as i32 };
                    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                    let _ = UpdateLayeredWindow(win, None, Some(&to), Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                }
                _ => { DispatchMessageW(&m); }
            }
        }
    });
}
