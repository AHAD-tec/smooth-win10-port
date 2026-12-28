//! Custom features, on their own thread: ghost mode, X-ray peek, keyboard thock, click ripples.
use smooth_core::config::Custom;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::OnceLock;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static GHOST: AtomicBool = AtomicBool::new(false);
static ALPHA: AtomicU32 = AtomicU32::new(0);
static XRAY: AtomicBool = AtomicBool::new(false);
static THOCK: AtomicBool = AtomicBool::new(false);
static RIPPLE: AtomicBool = AtomicBool::new(false);
static TID: AtomicU32 = AtomicU32::new(0);
static HELD: AtomicBool = AtomicBool::new(false);
static SOUND: AtomicU32 = AtomicU32::new(0);
static VOLUME: AtomicU32 = AtomicU32::new(50);
static DOWN: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];
static CLICKS: AtomicBool = AtomicBool::new(false);
static CSOUND: AtomicU32 = AtomicU32::new(0);
static CVOLUME: AtomicU32 = AtomicU32::new(50);
/// Keys of each shortcut (ghost, X-ray), one byte per key in the order pressed.
static KEYS: [AtomicU32; 10] = { const fn k(v: u32) -> AtomicU32 { AtomicU32::new(v) } [k(0x47_A4_A2), k(0x58_A4), k(0x5A_A4_A2), k(0x42_A4_A2), k(0x44_A4_A2), k(0x41_A4_A2), k(0x54_A4_A2), k(0x55_A4_A2), k(0x59_A4_A2), k(0xA4_A2)] };
/// Which shortcut is being recorded (1 or 2), and what is pressed so far.
static REC: AtomicU32 = AtomicU32::new(0);
static TAKEN: AtomicU32 = AtomicU32::new(0);
static SEEN: AtomicU32 = AtomicU32::new(u32::MAX);
/// 0 purple, 1 own picture, 2 Windows wallpaper.
pub static BG: AtomicU32 = AtomicU32::new(0);
pub static PICK: AtomicBool = AtomicBool::new(false);
static PICKED: AtomicU32 = AtomicU32::new(u32::MAX);
pub fn bg_file() -> std::path::PathBuf {
    file().with_file_name("smooth-custom-bg.txt")
}
/// The default backdrop: violet and pink above, deep blue below.
pub fn purple(bgra: &mut [u8], w: usize) {
    let h = (bgra.len() / 4 / w).max(1);
    let k = crate::season::colours();
    for (i, p) in bgra.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
        let mix = |c: usize| ((k[0][c] + (k[1][c] - k[0][c]) * x) * (1.0 - y) + (k[2][c] + (k[3][c] - k[2][c]) * x) * y) as u8;
        p.copy_from_slice(&[mix(2), mix(1), mix(0), 255]);
    }
}
const SETUP: u32 = WM_APP + 1;
const CLICK: u32 = WM_APP + 2;
const PEEK: u32 = WM_APP + 3;
const SIZE_PX: i32 = 300;

fn file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("smooth-custom-keys.txt")
}

/// The shortcut as text, for the settings page.
/// The window-message ids of the shortcuts from the third one on, and who listens.
const IDS: [usize; 7] = [9, 11, 12, 13, 14, 15, 16];
static LISTENERS: [AtomicU32; 7] = [const { AtomicU32::new(0) }; 7];
/// Called by a feature's thread instead of registering a fixed hotkey.
pub fn bind(id: usize) {
    if let Some(i) = IDS.iter().position(|x| *x == id) {
        LISTENERS[i].store(unsafe { windows::Win32::System::Threading::GetCurrentThreadId() }, Relaxed);
    }
}
/// Are all the keys of this shortcut down?
pub fn held_down(i: usize) -> bool {
    let keys = KEYS[i].load(Relaxed);
    keys != 0 && keys.to_le_bytes().iter().all(|k| *k == 0 || DOWN[*k as usize].load(Relaxed))
}

pub fn record(i: usize) {
    TAKEN.store(0, Relaxed);
    REC.store(i as u32 + 1, Relaxed);
}
pub fn label(i: usize) -> String {
    let keys = KEYS[i].load(Relaxed).to_le_bytes();
    let name = |vk: u8| unsafe {
        let scan = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX);
        let l = ((scan & 0xFF) << 16 | u32::from(scan >> 8 == 0xE0) << 24) as i32;
        let mut b = [0u16; 32];
        let n = GetKeyNameTextW(l, &mut b).max(0) as usize;
        String::from_utf16_lossy(&b[..n])
    };
    keys.iter().filter(|k| **k != 0).map(|k| name(*k)).collect::<Vec<_>>().join(" + ")
}

/// Is `vk` the last key of this shortcut, with all the others held?
fn hit(i: usize, vk: u32) -> bool {
    let keys: Vec<u8> = KEYS[i].load(Relaxed).to_le_bytes().into_iter().filter(|k| *k != 0).collect();
    keys.split_last().is_some_and(|(last, held)| *last as u32 == vk && held.iter().all(|k| DOWN[*k as usize].load(Relaxed)))
}

pub fn picture() -> std::path::PathBuf {
    file().with_file_name("smooth-custom-background.txt")
}

pub fn apply(c: &Custom) {
    crate::zap::ON.store(c.zap, Relaxed);
    crate::ai::ON.store(c.ai, Relaxed);
    crate::ai::BAR.store(c.ai_bar, Relaxed);
    crate::intro::ON.store(c.intro, Relaxed);
    crate::toys::UNDO.store(c.undo, Relaxed);
    crate::files::FAN.store(c.fan, Relaxed);
    crate::files::POP.store(c.popout, Relaxed);
    crate::files::LOOK.store(c.look, Relaxed);
    crate::toys::UFO.store(c.ufo, Relaxed);
    crate::toys::BONSAI.store(c.bonsai, Relaxed);
    crate::season::PICK.store(c.season as u32, Relaxed);
    crate::play::PORTAL.store(c.portal, Relaxed);
    crate::play::COLOR.store(c.portal_color as u32, Relaxed);
    crate::play::SMASH.store(c.smash, Relaxed);
    crate::play::WHEEL.store(c.wheel, Relaxed);
    crate::fx::HOLE.store(c.hole, Relaxed);
    crate::fx::COMBO.store(c.combo, Relaxed);
    crate::fx::BUBBLE.store(c.bubble, Relaxed);
    BG.store(c.bg as u32, Relaxed);
    crate::cat::SIZE.store(c.cat as u32, Relaxed);
    let before = PICKED.swap(c.bg_pick as u32, Relaxed);
    if before != u32::MAX && before != c.bg_pick as u32 {
        PICK.store(true, Relaxed);
    }
    let now = u32::from_le_bytes([c.rec_ghost, c.rec_xray, 0, 0]);
    let before = SEEN.swap(now, Relaxed);
    if before == u32::MAX {
        // First call: read the saved shortcuts.
        if let Ok(t) = std::fs::read_to_string(file()) {
            for (k, v) in KEYS.iter().zip(t.lines()) {
                k.store(v.parse().unwrap_or(0), Relaxed);
            }
        }
    } else if before != now {
        TAKEN.store(0, Relaxed);
        REC.store(if before as u8 != c.rec_ghost { 1 } else { 2 }, Relaxed);
    }
    GHOST.store(c.ghost, Relaxed);
    ALPHA.store(c.ghost_opacity as u32, Relaxed);
    XRAY.store(c.xray, Relaxed);
    THOCK.store(c.thock, Relaxed);
    RIPPLE.store(c.ripple, Relaxed);
    let (s, v) = (c.sound.min(3) as u32, c.volume as u32);
    // Let a new choice be heard at once.
    let changed = (SOUND.swap(s, Relaxed) != s) | (VOLUME.swap(v, Relaxed) != v);
    if changed && c.thock && TID.load(Relaxed) != 0 {
        play(s, v);
    }
    CLICKS.store(c.click, Relaxed);
    let (k, l) = (c.click_sound.min(3) as u32, c.click_volume as u32);
    let changed = (CSOUND.swap(k, Relaxed) != k) | (CVOLUME.swap(l, Relaxed) != l);
    if changed && c.click && TID.load(Relaxed) != 0 {
        play(k, l);
    }
    post(SETUP, 0, 0);
}

fn post(m: u32, w: usize, l: isize) {
    let t = TID.load(Relaxed);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, m, WPARAM(w), LPARAM(l));
        }
    }
}

/// One key sound as a WAV file in memory. 0 click, 1 thock, 2 typewriter, 3 bubble.
fn wav(kind: u32, volume: u32) -> Vec<u8> {
    let n = 900u32;
    let mut v = b"RIFF".to_vec();
    v.extend((36 + n * 2).to_le_bytes());
    v.extend(b"WAVEfmt ");
    for x in [16u32, 0x0001_0001, 44100, 88200, 0x0010_0002] {
        v.extend(x.to_le_bytes());
    }
    v.extend(b"data");
    v.extend((n * 2).to_le_bytes());
    let (mut seed, mut last) = (1u32, 0.0f32);
    for i in 0..n {
        let t = i as f32 / 44100.0;
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let noise = (seed >> 16) as f32 / 32768.0 - 1.0;
        let hiss = (noise - last) * 0.5;
        last = noise;
        let tone = |f: f32| (t * f * std::f32::consts::TAU).sin();
        let fade = |k: f32| (-t * k).exp();
        // A second, smaller hit a few milliseconds later: the switch coming to rest.
        let again = if t > 0.008 { (-(t - 0.008) * 900.0).exp() } else { 0.0 };
        let s = match kind {
            0 => hiss * (fade(900.0) + 0.6 * again) + 0.25 * tone(4200.0) * fade(700.0),
            1 => 0.7 * tone(320.0) * fade(260.0) + hiss * fade(1200.0),
            2 => hiss * fade(350.0) + 0.35 * tone(2100.0) * fade(300.0) + 0.5 * hiss * again,
            _ => 0.8 * tone(600.0 + t * 30000.0) * fade(230.0),
        };
        let s = s.clamp(-1.0, 1.0) * volume as f32 / 100.0 * 30000.0;
        v.extend((s as i16).to_le_bytes());
    }
    v
}

fn play(kind: u32, volume: u32) {
    static ALL: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    let all = ALL.get_or_init(|| (0..16).map(|i| wav(i / 4, (i % 4 + 1) * 25)).collect());
    let at = kind * 4 + (volume / 25).clamp(1, 4) - 1;
    unsafe {
        let _ = PlaySoundW(PCWSTR(all[at as usize].as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 {
            let vk = (*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode;
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let fresh = !DOWN[(vk & 255) as usize].swap(down, Relaxed);
            let rec = REC.load(Relaxed);
            if rec != 0 {
                let taken = TAKEN.load(Relaxed);
                if down && vk == 0x1B {
                    REC.store(0, Relaxed);
                } else if down && fresh && taken >> 24 == 0 {
                    let free = (0..4).find(|i| taken >> (i * 8) & 255 == 0).unwrap_or(3);
                    TAKEN.store(taken | (vk & 255) << (free * 8), Relaxed);
                } else if !down && taken != 0 {
                    // The first release ends the recording.
                    KEYS[rec as usize - 1].store(taken, Relaxed);
                    REC.store(0, Relaxed);
                    let _ = std::fs::write(file(), KEYS.iter().map(|k| k.load(Relaxed).to_string()).collect::<Vec<_>>().join("\n"));
                }
                // Releases go through, so that no key stays stuck.
                if down {
                    return LRESULT(1);
                }
            } else {
                for i in 0..7 {
                    if down && fresh && hit(i + 2, vk) {
                        let _ = PostThreadMessageW(LISTENERS[i].load(Relaxed), WM_HOTKEY, WPARAM(IDS[i]), LPARAM(0));
                    }
                }
                if down && fresh && GHOST.load(Relaxed) && hit(0, vk) {
                    post(WM_HOTKEY, 0, 0);
                }
                if down && fresh && XRAY.load(Relaxed) && hit(1, vk) && !HELD.swap(true, Relaxed) {
                    post(PEEK, 1, 0);
                }
                if !down && KEYS[1].load(Relaxed).to_le_bytes().contains(&(vk as u8)) && HELD.swap(false, Relaxed) {
                    post(PEEK, 0, 0);
                }
            }
            if down && fresh {
                crate::fx::TYPED.fetch_add(1, Relaxed);
            }
            // A held key sounds once.
            if down && fresh && THOCK.load(Relaxed) {
                play(SOUND.load(Relaxed), VOLUME.load(Relaxed));
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) && CLICKS.load(Relaxed) {
            play(CSOUND.load(Relaxed), CVOLUME.load(Relaxed));
        }
        if code >= 0 && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN) && RIPPLE.load(Relaxed) {
            let p = (*(l.0 as *const MSLLHOOKSTRUCT)).pt;
            post(CLICK, p.x as usize, p.y as isize);
        }
        CallNextHookEx(None, code, w, l)
    }
}

unsafe fn front() -> Option<HWND> {
    unsafe {
        let h = GetForegroundWindow();
        let mut name = [0u16; 64];
        let n = GetClassNameW(h, &mut name) as usize;
        let class = String::from_utf16_lossy(&name[..n]);
        (!h.0.is_null() && !matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")).then_some(h)
    }
}

type Saved = Option<(HWND, isize)>;

unsafe fn fade(alpha: u8, through: bool) -> Saved {
    unsafe {
        let h = front()?;
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let extra = if through { WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 } else { WS_EX_LAYERED.0 };
        SetWindowLongPtrW(h, GWL_EXSTYLE, style | extra as isize);
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), alpha, LWA_ALPHA);
        if through {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        Some((h, style))
    }
}

unsafe fn restore(s: &mut Saved) {
    unsafe {
        if let Some((h, style)) = s.take() {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongPtrW(h, GWL_EXSTYLE, style);
            if style as u32 & WS_EX_TOPMOST.0 == 0 {
                let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
}

unsafe fn busy() -> bool {
    unsafe {
        let Some(h) = front() else { return false };
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        r.right - r.left >= GetSystemMetrics(SM_CXSCREEN) && r.bottom - r.top >= GetSystemMetrics(SM_CYSCREEN)
    }
}

/// A ring of water: the picture behind is bent where the wave is passing.
unsafe fn frame(win: HWND, dc: HDC, bits: *mut u32, at: POINT, t: f32, snap: &[u32]) {
    unsafe {
        let n = SIZE_PX;
        let out = std::slice::from_raw_parts_mut(bits, (n * n) as usize);
        let half = n as f32 / 2.0;
        for (i, o) in out.iter_mut().enumerate() {
            let (x, y) = ((i as i32 % n) as f32 - half, (i as i32 / n) as f32 - half);
            let d = (x * x + y * y).sqrt().max(1.0);
            let off = d - t * (half - 30.0);
            let env = (-(off / 26.0).powi(2)).exp() * (1.0 - t).powf(1.3) * ((half - d) / 16.0).clamp(0.0, 1.0);
            if env <= 0.01 {
                *o = 0;
                continue;
            }
            let wave = (off * 0.27).sin() * env * 18.0;
            let sx = (half + x + x / d * wave).clamp(0.0, n as f32 - 2.0);
            let sy = (half + y + y / d * wave).clamp(0.0, n as f32 - 2.0);
            let (ix, iy, fx, fy) = (sx as usize, sy as usize, sx.fract(), sy.fract());
            let at = |a: usize, b: usize, s: u32| ((snap[b * n as usize + a] >> s) & 255) as f32;
            let alpha = (env * 6.0).min(1.0);
            // Light from the upper left catches the crests.
            let facing = (-(x + y) / d * 0.7).max(0.0) + 0.35;
            let shine = (wave.max(0.0) / 18.0).powi(2) * 150.0 * facing;
            let c = |s: u32| {
                let top = at(ix, iy, s) * (1.0 - fx) + at(ix + 1, iy, s) * fx;
                let low = at(ix, iy + 1, s) * (1.0 - fx) + at(ix + 1, iy + 1, s) * fx;
                ((top * (1.0 - fy) + low * fy + shine).min(255.0) * alpha) as u32
            };
            *o = (alpha * 255.0) as u32 * 0x0100_0000 | c(16) << 16 | c(8) << 8 | c(0);
        }
        let size = SIZE { cx: n, cy: n };
        let to = POINT { x: at.x - n / 2, y: at.y - n / 2 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = UpdateLayeredWindow(win, None, Some(&to), Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
    }
}

pub fn start() {
    crate::zap::start();
    crate::fx::start();
    crate::play::start();
    crate::ai::start();
    crate::intro::start();
    crate::toys::start();
    crate::art::desktop_button();
    crate::files::start();
    crate::art::desktop_button();
    crate::art::desktop_button();
    crate::season::start();
    std::thread::spawn(|| unsafe {
        let mut m = MSG::default();
        let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
        TID.store(GetCurrentThreadId(), Relaxed);
        let _k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), None, 0);
        let _m = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0);
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(win) = CreateWindowExW(ex, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) else { return };
        let dc = CreateCompatibleDC(None);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: SIZE_PX, biHeight: -SIZE_PX, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
        SelectObject(dc, bmp.into());
         let (mut ghost, mut peek): (Saved, Saved) = (None, None);
        let mut snap: Vec<u32> = vec![];
        let (mut at, mut t, mut timer) = (POINT::default(), 0.0f32, 0usize);
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            match m.message {
                WM_HOTKEY if ghost.is_some() => restore(&mut ghost),
                WM_HOTKEY => ghost = fade(ALPHA.load(Relaxed) as u8, true),
                SETUP => {
                    if !GHOST.load(Relaxed) {
                        restore(&mut ghost);
                    }
                }
                PEEK => {
                    restore(&mut peek);
                    if m.wParam.0 == 1 && ghost.is_none() {
                        peek = fade(0, false);
                    }
                }
                CLICK if !busy() => {
                    at = POINT { x: m.wParam.0 as i32, y: m.lParam.0 as i32 };
                    t = 0.0;
                    let _ = ShowWindow(win, SW_HIDE);
                    let screen = GetDC(None);
                    let _ = BitBlt(dc, 0, 0, SIZE_PX, SIZE_PX, Some(screen), at.x - SIZE_PX / 2, at.y - SIZE_PX / 2, SRCCOPY);
                    ReleaseDC(None, screen);
                    let _ = GdiFlush();
                    snap = std::slice::from_raw_parts(bits.cast::<u32>(), (SIZE_PX * SIZE_PX) as usize).to_vec();
                    frame(win, dc, bits.cast(), at, 0.01, &snap);
                    let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
                    if timer == 0 {
                        timer = SetTimer(None, 0, 16, None);
                    }
                }
                WM_TIMER if m.hwnd.0.is_null() && m.wParam.0 == timer => {
                    t += 0.05;
                    if t >= 1.0 {
                        let _ = KillTimer(None, timer);
                        timer = 0;
                        let _ = ShowWindow(win, SW_HIDE);
                    } else {
                        frame(win, dc, bits.cast(), at, t, &snap);
                    }
                }
                _ => {
                    DispatchMessageW(&m);
                }
            }
        }
    });
}
