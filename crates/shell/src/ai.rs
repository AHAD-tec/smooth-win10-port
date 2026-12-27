//! Ask AI (Ctrl+Alt+A): a small chat window over NVIDIA NIM. Requests go through curl.exe.
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static ON: AtomicBool = AtomicBool::new(false);
static TID: AtomicU32 = AtomicU32::new(0);
static ANSWER: Mutex<String> = Mutex::new(String::new());
static MODELS: Mutex<Vec<String>> = Mutex::new(Vec::new());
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
        let body = serde_json::json!({ "model": model, "messages": [{ "role": "user", "content": question }], "max_tokens": 1500 });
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
        let _ = RegisterHotKey(None, 13, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'A' as u32);
        let (mut win, mut key, mut model, mut out, mut input) = (HWND::default(), HWND::default(), HWND::default(), HWND::default(), HWND::default());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_HOTKEY && ON.load(Relaxed) {
                if !IsWindow(Some(win)).as_bool() {
                    win = CreateWindowExW(WS_EX_TOPMOST, w!("STATIC"), w!("Ask AI"), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN, 200, 100, 536, 560, None, None, None, None).unwrap_or_default();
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
