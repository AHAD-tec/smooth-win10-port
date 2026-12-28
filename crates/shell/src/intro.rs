//! A second of anime impact when the bar starts: flash, speed lines, shock rings.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static ON: AtomicBool = AtomicBool::new(false);

pub fn start() {
    std::thread::spawn(|| unsafe {
        // Time for the settings to be read.
        std::thread::sleep(Duration::from_millis(900));
        if !ON.load(Relaxed) {
            return;
        }
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let Ok(win) = CreateWindowExW(ex, w!("STATIC"), None, WS_POPUP, 0, 0, sw, 320, None, None, None, None) else { return };
        let Some(mut c) = crate::art::Canvas::new(sw, 320) else { return };
        let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
        let started = std::time::Instant::now();
        loop {
            let t = started.elapsed().as_secs_f32() / 1.6;
            if t >= 1.0 {
                break;
            }
            c.clear();
            let ease = 1.0 - (1.0 - t).powi(3);
            let fade = (1.0 - t).powf(1.5);
            for y in 0..320 {
                let dy = (y - 295) as f32;
                for x in 0..sw {
                    let dx = (x - sw / 2) as f32;
                    let d = dx.hypot(dy * 3.2);
                    let ring = (-((d - ease * sw as f32 * 0.62) / 38.0).powi(2)).exp();
                    let echo = (-((d - ease * sw as f32 * 0.4) / 16.0).powi(2)).exp() * 0.6;
                    let beam = (-(dy / (3.0 + 30.0 * fade)).powi(2)).exp() * (1.0 - (dx.abs() / (ease * sw as f32 * 0.6 + 1.0)).powi(2)).max(0.0);
                    let a = (ring + echo + beam) * fade;
                    if a > 0.01 {
                        let rgb = if beam > 0.5 { 0xFF_EEFF } else if ring > echo { 0xA0_7CFF } else { 0xFF_74C0 };
                        c.dot(x, y, rgb, a);
                    }
                }
            }
            for i in 0..46 {
                let f = i as f32;
                let x = sw as f32 / 2.0 + (f * 2.399).cos() * ease * (120.0 + (f * 37.0) % 620.0);
                let y = 295.0 - ease * (40.0 + (f * 53.0) % 240.0);
                c.glow(x, y, 4.0 + f % 4.0, 0xD8_C8FF, fade);
            }
            c.show(win, Some(POINT { x: 0, y: sh - 320 }));
            std::thread::sleep(Duration::from_millis(12));
        }
        let _ = DestroyWindow(win);
    });
}
