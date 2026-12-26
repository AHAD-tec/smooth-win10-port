//! Ghost mode (Ctrl+Alt+G) and keyboard thock (Ctrl+Alt+K), on their own thread.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static THOCK: AtomicBool = AtomicBool::new(false);

/// A short, low, fading knock as a WAV file in memory.
fn wav() -> &'static [u8] {
    static W: OnceLock<Vec<u8>> = OnceLock::new();
    W.get_or_init(|| {
        let n = 1100u32;
        let mut v = b"RIFF".to_vec();
        v.extend((36 + n * 2).to_le_bytes());
        v.extend(b"WAVEfmt ");
        for x in [16u32, 0x0001_0001, 22050, 44100, 0x0010_0002] {
            v.extend(x.to_le_bytes());
        }
        v.extend(b"data");
        v.extend((n * 2).to_le_bytes());
        for i in 0..n {
            let t = i as f32 / 22050.0;
            let s = (t * 180.0 * std::f32::consts::TAU).sin() * (-t * 110.0).exp();
            v.extend(((s * 14000.0) as i16).to_le_bytes());
        }
        v
    })
}

unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 && w.0 as u32 == WM_KEYDOWN && THOCK.load(Relaxed) {
            let _ = PlaySoundW(PCWSTR(wav().as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// Make the front window see-through and click-through, or give the last one back.
unsafe fn ghost(saved: &mut Option<(HWND, isize)>) {
    unsafe {
        if let Some((h, style)) = saved.take() {
            SetWindowLongPtrW(h, GWL_EXSTYLE, style);
            if style as u32 & WS_EX_TOPMOST.0 == 0 {
                let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            return;
        }
        let h = GetForegroundWindow();
        let mut name = [0u16; 64];
        let n = GetClassNameW(h, &mut name) as usize;
        let class = String::from_utf16_lossy(&name[..n]);
        if h.0.is_null() || matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            return;
        }
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, style | (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize);
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 190, LWA_ALPHA);
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        *saved = Some((h, style));
    }
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
        let _ = RegisterHotKey(None, 1, mods, 'G' as u32);
        let _ = RegisterHotKey(None, 2, mods, 'K' as u32);
        let _hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), None, 0);
        let mut saved = None;
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_HOTKEY {
                match m.wParam.0 {
                    1 => ghost(&mut saved),
                    _ => {
                        THOCK.fetch_xor(true, Relaxed);
                    }
                }
            }
        }
    });
}
