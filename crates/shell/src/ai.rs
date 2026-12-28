//! Ask AI (Ctrl+Alt+A): a small chat window over NVIDIA NIM. Requests go through curl.exe.
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, GetStockObject, SetWindowRgn, DEFAULT_GUI_FONT};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static ON: AtomicBool = AtomicBool::new(false);
static TID: AtomicU32 = AtomicU32::new(0);
static ANSWER: Mutex<String> = Mutex::new(String::new());
static MODELS: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub static BAR: AtomicBool = AtomicBool::new(false);
static ATTACH: Mutex<Option<String>> = Mutex::new(None);

fn base64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// The question, with the attached file in a form the model can read.
fn content(question: String) -> serde_json::Value {
    use serde_json::json;
    let Some(path) = ATTACH.lock().unwrap().take() else { return json!(question) };
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
        let kind = if ext == "jpg" { "jpeg" } else { &ext };
        let data = base64(&std::fs::read(&path).unwrap_or_default());
        return json!([{ "type": "text", "text": question }, { "type": "image_url", "image_url": { "url": format!("data:image/{kind};base64,{data}") } }]);
    }
    // Documents go through markitdown, if it is installed; anything else is read as text.
    let converted = std::process::Command::new("markitdown").arg(&path).creation_flags(0x0800_0000).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let text = converted.or_else(|| std::fs::read_to_string(&path).ok().filter(|t| !t.contains('\0')));
    let text: String = text.map_or_else(|| "(This file could not be read as text.)".into(), |t| t.chars().take(60_000).collect());
    json!(format!("{question}\n\nAttached file {path}:\n{text}"))
}

/// Copy what is selected and give it back as text.
unsafe fn selection() -> String {
    unsafe {
        use windows::Win32::System::DataExchange::*;
        use windows::Win32::System::Memory::*;
        while GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 || GetAsyncKeyState(VK_MENU.0 as i32) < 0 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let key = |vk: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
        SendInput(&[key(VK_CONTROL, false), key(VK_C, false), key(VK_C, true), key(VK_CONTROL, true)], size_of::<INPUT>() as i32);
        std::thread::sleep(std::time::Duration::from_millis(200));
        let mut out = String::new();
        if OpenClipboard(None).is_ok() {
            // 13 is CF_UNICODETEXT.
            if let Ok(h) = GetClipboardData(13) {
                let h = HGLOBAL(h.0);
                let p = GlobalLock(h) as *const u16;
                if !p.is_null() {
                    let n = (0..20_000).take_while(|i| *p.add(*i) != 0).count();
                    out = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                    let _ = GlobalUnlock(h);
                }
            }
            let _ = CloseClipboard();
        }
        out
    }
}

static NEXT: Mutex<String> = Mutex::new(String::new());

fn open(url: &str) {
    let _ = std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn();
}

fn rupees(chosen: String) {
    std::thread::spawn(move || {
        let number: String = chosen.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
        let rate = curl("url = \"https://open.er-api.com/v6/latest/USD\"\n".into()).and_then(|v| v["rates"]["PKR"].as_f64());
        let text = match (number.parse::<f64>(), rate) {
            (Ok(n), Some(r)) => format!("${n} = Rs {:.0}  (1 USD = Rs {r:.2})", n * r),
            _ => "Select an amount in dollars first, with the internet on.".to_string(),
        };
        unsafe {
            MessageBoxW(None, PCWSTR(wide(&text).as_ptr()), w!("Dollars to rupees"), MB_OK | MB_TOPMOST);
        }
    });
}

/// Box any part of the screen (a video too); the model reads and translates it.
fn read_screen() {
    std::thread::spawn(|| {
        let shot = file("smooth-ai-shot.jpg");
        let script = format!("Add-Type -AssemblyName System.Windows.Forms,System.Drawing; [Windows.Forms.Clipboard]::Clear(); (New-Object -ComObject WScript.Shell) | Out-Null; Start-Process 'ms-screenclip:'; foreach($i in 1..60) {{ Start-Sleep -Milliseconds 500; $p = [Windows.Forms.Clipboard]::GetImage(); if ($p) {{ $p.Save('{}', [Drawing.Imaging.ImageFormat]::Jpeg); exit 0 }} }}; exit 1", shot.to_string_lossy());
        let ok = std::process::Command::new("powershell.exe").args(["-NoProfile", "-STA", "-Command", &script]).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success());
        if ok {
            *ATTACH.lock().unwrap() = Some(shot.to_string_lossy().into_owned());
            *NEXT.lock().unwrap() = "Write out the text in this picture, then translate it into English.".to_string();
            post(WM_APP + 4);
        }
    });
}

unsafe fn menu(owner: HWND) -> i32 {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        for (id, label) in [w!("Translate"), w!("Search the web"), w!("Dollars to PKR"), w!("Read text on screen or video")].into_iter().enumerate() {
            let _ = AppendMenuW(m, MF_STRING, id + 1, label);
        }
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let _ = SetForegroundWindow(owner);
        let pick = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY, at.x, at.y, None, owner, None).0;
        let _ = DestroyMenu(m);
        pick
    }
}

const API: &str = "https://integrate.api.nvidia.com/v1";

fn file(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(name)
}

/// Run curl with its settings on stdin, so that the key never shows on a command line.
fn curl(config: String) -> Option<serde_json::Value> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut c = Command::new("curl.exe").args(["-s", "--max-time", "120", "-K", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).creation_flags(0x0800_0000).spawn().ok()?;
    c.stdin.take()?.write_all(config.as_bytes()).ok()?;
    serde_json::from_slice(&c.wait_with_output().ok()?.stdout).ok()
}

fn post(msg: u32) {
    unsafe {
        let _ = PostThreadMessageW(TID.load(Relaxed), msg, WPARAM(0), LPARAM(0));
    }
}

/// The makers asked for, as their ids begin on NIM. None of them is NVIDIA.
fn load_models() {
    std::thread::spawn(|| {
        let list = curl(format!("url = \"{API}/models\"\n"));
        let found: Vec<String> = list
            .as_ref()
            .and_then(|v| v["data"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|m| m["id"].as_str())
            .filter(|id| ["moonshotai/", "z-ai/", "zai-org/", "deepseek-ai/", "minimaxai/", "stepfun"].iter().any(|p| id.starts_with(p)))
            .map(str::to_string)
            .collect();
        *MODELS.lock().unwrap() = found;
        post(WM_APP + 2);
    });
}

fn ask(key: String, model: String, question: String) {
    std::thread::spawn(move || {
        let body = serde_json::json!({ "model": model, "messages": [{ "role": "user", "content": content(question) }], "max_tokens": 1500 });
        let path = file("smooth-ai-request.json");
        let _ = std::fs::write(&path, body.to_string());
        let data = path.to_string_lossy().replace('\\', "/");
        let reply = curl(format!("url = \"{API}/chat/completions\"\nheader = \"Authorization: Bearer {key}\"\nheader = \"Content-Type: application/json\"\ndata-binary = \"@{data}\"\n"));
        let _ = std::fs::remove_file(&path);
        let text = match &reply {
            Some(v) => v["choices"][0]["message"]["content"].as_str().map_or_else(|| v.to_string(), str::to_string),
            None => "No answer. Check the internet, the key and the model.".to_string(),
        };
        *ANSWER.lock().unwrap() = text.replace('\n', "\r\n");
        post(WM_APP + 1);
    });
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

unsafe fn child(parent: HWND, class: PCWSTR, text: &str, style: u32, y: i32, h: i32) -> HWND {
    unsafe {
        let t = wide(text);
        let c = CreateWindowExW(WINDOW_EX_STYLE(0), class, PCWSTR(t.as_ptr()), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), 12, y, 496, h, Some(parent), None, None, None).unwrap_or_default();
        SendMessageW(c, WM_SETFONT, Some(WPARAM(GetStockObject(DEFAULT_GUI_FONT).0 as usize)), Some(LPARAM(1)));
        c
    }
}

unsafe fn text(h: HWND) -> String {
    unsafe {
        let mut b = vec![0u16; 8000];
        let n = GetWindowTextW(h, &mut b) as usize;
        String::from_utf16_lossy(&b[..n])
    }
}

unsafe fn set(h: HWND, s: &str) {
    unsafe {
        let _ = SetWindowTextW(h, PCWSTR(wide(s).as_ptr()));
    }
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        TID.store(GetCurrentThreadId(), Relaxed);
        crate::extras::bind(13);
        crate::extras::bind(14);
        // The prompt bar on the taskbar: a grip, an attach button and a box to type in.
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let bar = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP | WS_CLIPCHILDREN, 8, sh - 46, 236, 34, None, None, None, None).unwrap_or_default();
        let _ = SetWindowRgn(bar, Some(CreateRoundRectRgn(0, 0, 236, 34, 34, 34)), true);
        crate::art::darken(bar);
        let part = |class: PCWSTR, label: &str, style: u32, x: i32, y: i32, w_: i32, h: i32| {
            let c = child(bar, class, label, style, y, h);
            let _ = SetWindowPos(c, None, x, y, w_, h, SWP_NOZORDER);
            c
        };
        // 0x100 makes a label clickable, 0x201 centres it.
        let grip = part(w!("STATIC"), "AI", 0x301, 6, 6, 28, 22);
        let plus = part(w!("STATIC"), "+", 0x301, 36, 6, 24, 22);
        let quick = part(w!("EDIT"), "", 0x80, 64, 8, 158, 20);
        let cue = wide("Ask anything...");
        SendMessageW(quick, 0x1501, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize)));
        DragAcceptFiles(bar, true);
        DragAcceptFiles(quick, true);
        SetTimer(None, 0, 400, None);
        let mut pending = String::new();
        let (mut win, mut key, mut model, mut out, mut input) = (HWND::default(), HWND::default(), HWND::default(), HWND::default(), HWND::default());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_TIMER && m.hwnd.0.is_null() {
                let spot = crate::dock::get(0);
                let show = ON.load(Relaxed) && spot.is_some();
                if let Some(d) = spot {
                    let (w_, h) = (d.right - d.left, d.bottom - d.top);
                    let _ = SetWindowPos(bar, Some(HWND_TOPMOST), d.left, d.top, w_, h, SWP_NOACTIVATE);
                    let _ = SetWindowRgn(bar, Some(CreateRoundRectRgn(0, 0, w_, h, h, h)), true);
                    let _ = SetWindowPos(grip, None, 6, (h - 22) / 2, 28, 22, SWP_NOZORDER | SWP_NOACTIVATE);
                    let _ = SetWindowPos(plus, None, 36, (h - 22) / 2, 24, 22, SWP_NOZORDER | SWP_NOACTIVATE);
                    let _ = SetWindowPos(quick, None, 64, (h - 20) / 2, w_ - 76, 20, SWP_NOZORDER | SWP_NOACTIVATE);
                    let emblem = ["AI", "\u{2744}", "\u{2740}", "\u{2600}", "\u{2767}", "AI"][crate::season::now() as usize % 6];
                    if text(grip) != emblem {
                        set(grip, emblem);
                    }
                }
                let front = GetForegroundWindow();
                let mut r = RECT::default();
                let _ = GetWindowRect(front, &mut r);
                let mut name = [0u16; 16];
                let n = GetClassNameW(front, &mut name) as usize;
                let full = r.bottom - r.top >= sh && r.right - r.left >= GetSystemMetrics(SM_CXSCREEN) && !matches!(String::from_utf16_lossy(&name[..n]).as_str(), "Progman" | "WorkerW");
                let _ = ShowWindow(bar, if show && !full { SW_SHOWNOACTIVATE } else { SW_HIDE });
                continue;
            }
            if m.message == WM_LBUTTONDOWN && m.hwnd == grip {
                let _ = ReleaseCapture();
                SendMessageW(bar, WM_NCLBUTTONDOWN, Some(WPARAM(2)), None);
                continue;
            }
            if m.message == WM_LBUTTONDOWN && m.hwnd == plus {
                std::thread::spawn(|| {
                    if let Some(f) = crate::pick::file() {
                        *ATTACH.lock().unwrap() = Some(f);
                        post(WM_APP + 3);
                    }
                });
                continue;
            }
            if m.message == WM_DROPFILES {
                let drop = HDROP(m.wParam.0 as *mut _);
                let mut b = [0u16; 1024];
                let n = DragQueryFileW(drop, 0, Some(&mut b)) as usize;
                DragFinish(drop);
                *ATTACH.lock().unwrap() = Some(String::from_utf16_lossy(&b[..n]));
                post(WM_APP + 3);
                continue;
            }
            if m.message == WM_APP + 4 {
                pending = std::mem::take(&mut *NEXT.lock().unwrap());
                let _ = PostThreadMessageW(TID.load(Relaxed), WM_HOTKEY, WPARAM(13), LPARAM(0));
                continue;
            }
            if m.message == WM_APP + 3 {
                // The plus turns into a tick once a file is attached.
                set(plus, "\u{2713}");
                let _ = SetForegroundWindow(bar);
                let _ = SetFocus(Some(quick));
                continue;
            }
            if m.message == WM_KEYDOWN && m.hwnd == quick && m.wParam.0 == VK_RETURN.0 as usize {
                pending = text(quick);
                set(quick, "");
                set(plus, "+");
                let _ = PostThreadMessageW(TID.load(Relaxed), WM_HOTKEY, WPARAM(13), LPARAM(0));
                continue;
            }
            if m.message == WM_HOTKEY && m.wParam.0 == 14 && ON.load(Relaxed) {
                let chosen = selection();
                match menu(bar) {
                    1 if !chosen.is_empty() => {
                        pending = format!("Translate into English, and reply with the translation only:\n{chosen}");
                        let _ = PostThreadMessageW(TID.load(Relaxed), WM_HOTKEY, WPARAM(13), LPARAM(0));
                    }
                    2 if !chosen.is_empty() => {
                        let q: String = chosen.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                        open(&format!("https://www.google.com/search?q={q}"));
                    }
                    3 => rupees(chosen),
                    4 => read_screen(),
                    _ => {}
                }
                continue;
            }
            if m.message == WM_HOTKEY && ON.load(Relaxed) {
                if !IsWindow(Some(win)).as_bool() {
                    win = CreateWindowExW(WS_EX_TOPMOST, w!("STATIC"), w!("Ask AI"), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN, 200, 100, 536, 560, None, None, None, None).unwrap_or_default();
                    crate::art::darken(win);
                    let saved = std::fs::read_to_string(file("smooth-ai.txt")).unwrap_or_default();
                    let mut lines = saved.lines();
                    child(win, w!("STATIC"), "NVIDIA API key", 0, 8, 18);
                    // 0x20 hides it, 0x80 lets it scroll sideways.
                    key = child(win, w!("EDIT"), lines.next().unwrap_or(""), 0x0080_00A0, 26, 24);
                    child(win, w!("STATIC"), "Model (pick one, or type a new one)", 0, 56, 18);
                    // 2 is a drop-down that can also be typed in.
                    model = child(win, w!("COMBOBOX"), "", 0x0020_0042, 74, 220);
                    set(model, lines.next().unwrap_or(""));
                    out = child(win, w!("EDIT"), "Type below and press Enter.", 0x00A0_0844, 106, 350);
                    input = child(win, w!("EDIT"), "", 0x0080_0080, 470, 28);
                    load_models();
                }
                let _ = ShowWindow(win, SW_SHOW);
                let _ = SetForegroundWindow(win);
                let _ = SetFocus(Some(input));
                if !pending.is_empty() {
                    set(input, &std::mem::take(&mut pending));
                    let _ = PostMessageW(Some(input), WM_KEYDOWN, WPARAM(VK_RETURN.0 as usize), LPARAM(0));
                }
                continue;
            }
            if m.message == WM_APP + 1 {
                set(out, &ANSWER.lock().unwrap());
                continue;
            }
            if m.message == WM_APP + 2 {
                let typed = text(model);
                for id in MODELS.lock().unwrap().iter() {
                    let id = wide(id);
                    // 0x143 adds a line to the list.
                    SendMessageW(model, 0x0143, None, Some(LPARAM(id.as_ptr() as isize)));
                }
                if typed.is_empty() {
                    SendMessageW(model, 0x014E, Some(WPARAM(0)), None);
                }
                continue;
            }
            if m.message == WM_KEYDOWN && m.hwnd == input && m.wParam.0 == VK_RETURN.0 as usize {
                let (k, md, q) = (text(key).trim().to_string(), text(model).trim().to_string(), text(input));
                if k.is_empty() || md.is_empty() || q.is_empty() {
                    set(out, "I need a key, a model and a question.");
                } else {
                    let _ = std::fs::write(file("smooth-ai.txt"), format!("{k}\n{md}"));
                    set(out, "Thinking...");
                    set(input, "");
                    ask(k, md, q);
                }
                continue;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    });
}
