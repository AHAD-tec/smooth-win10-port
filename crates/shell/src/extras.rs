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

static GHOST: AtomicBool = AtomicBool::new(true);
static ALPHA: AtomicU32 = AtomicU32::new(0);
static GKEY: AtomicU32 = AtomicU32::new('G' as u32);
static XRAY: AtomicBool = AtomicBool::new(true);
static XKEY: AtomicU32 = AtomicU32::new(0xA3);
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
const SETUP: u32 = WM_APP + 1;
const CLICK: u32 = WM_APP + 2;
const PEEK: u32 = WM_APP + 3;
const SIZE_PX: i32 = 120;

pub fn apply(c: &Custom) {
    GHOST.store(c.ghost, Relaxed);
    ALPHA.store(c.ghost_opacity as u32, Relaxed);
    GKEY.store(c.ghost_key as u32, Relaxed);
    XRAY.store(c.xray, Relaxed);
    XKEY.store(c.xray_key as u32, Relaxed);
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
            if vk == XKEY.load(Relaxed) && XRAY.load(Relaxed) && HELD.swap(down, Relaxed) != down {
                post(PEEK, down as usize, 0);
            }
            let fresh = !DOWN[(vk & 255) as usize].swap(down, Relaxed);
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
        if code >= 0 && w.0 as u32 == WM_LBUTTONDOWN && RIPPLE.load(Relaxed) {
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

/// One frame of the ripple: two soft rings that grow and fade.
unsafe fn frame(win: HWND, dc: HDC, bits: *mut u32, at: POINT, t: f32) {
    unsafe {
        let px = std::slice::from_raw_parts_mut(bits, (SIZE_PX * SIZE_PX) as usize);
        let half = SIZE_PX as f32 / 2.0;
        for (i, p) in px.iter_mut().enumerate() {
            let d = ((i as i32 % SIZE_PX) as f32 - half).hypot((i as i32 / SIZE_PX) as f32 - half);
            let ring = |r: f32| (1.0 - (d - r).abs() / 7.0).max(0.0);
            let a = ((ring(t * 52.0) + 0.5 * ring(t * 30.0)).min(1.0) * (1.0 - t) * 170.0) as u32;
            *p = a << 24 | (a * 7 / 10) << 16 | (a * 9 / 10) << 8 | a;
        }
        let pos = POINT { x: at.x - SIZE_PX / 2, y: at.y - SIZE_PX / 2 };
        let size = SIZE { cx: SIZE_PX, cy: SIZE_PX };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = UpdateLayeredWindow(win, None, Some(&pos), Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
    }
}

pub fn start() {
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
        let register = || {
            let _ = UnregisterHotKey(None, 1);
            if GHOST.load(Relaxed) {
                let _ = RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, GKEY.load(Relaxed));
            }
        };
        register();
        let (mut ghost, mut peek): (Saved, Saved) = (None, None);
        let (mut at, mut t, mut timer) = (POINT::default(), 0.0f32, 0usize);
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            match m.message {
                WM_HOTKEY if ghost.is_some() => restore(&mut ghost),
                WM_HOTKEY => ghost = fade(ALPHA.load(Relaxed) as u8, true),
                SETUP => {
                    register();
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
                        frame(win, dc, bits.cast(), at, t);
                    }
                }
                _ => {
                    DispatchMessageW(&m);
                }
            }
        }
    });
}
