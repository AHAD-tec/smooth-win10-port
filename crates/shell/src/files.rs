//! Folder fan, download pop-out (both can be dragged from) and Space quick look.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::SystemTime;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{IBindCtx, IDataObject};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Ole::{IDropSource, OleInitialize, DROPEFFECT_COPY};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static FAN: AtomicBool = AtomicBool::new(false);
pub static POP: AtomicBool = AtomicBool::new(false);
pub static LOOK: AtomicBool = AtomicBool::new(false);
static TID: AtomicU32 = AtomicU32::new(0);
static SHOWING: AtomicBool = AtomicBool::new(false);
const ROW: i32 = 44;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

unsafe fn class(h: HWND) -> String {
    unsafe {
        let mut b = [0u16; 64];
        let n = GetClassNameW(h, &mut b) as usize;
        String::from_utf16_lossy(&b[..n])
    }
}

/// Is the keyboard in Explorer's file list (not renaming or searching)?
unsafe fn in_file_list() -> bool {
    unsafe {
        let front = GetForegroundWindow();
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        class(front) == "CabinetWClass" && GetGUIThreadInfo(GetWindowThreadProcessId(front, None), &mut info).is_ok() && class(info.hwndFocus) == "DirectUIHWND"
    }
}

unsafe extern "system" fn keys(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 && w.0 as u32 == WM_KEYDOWN && LOOK.load(Relaxed) {
            let vk = (*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode;
            let open = SHOWING.load(Relaxed);
            if (open && (vk == 0x20 || vk == 0x1B)) || (!open && vk == 0x20 && in_file_list()) {
                let _ = PostThreadMessageW(TID.load(Relaxed), WM_APP + 1, WPARAM(0), LPARAM(0));
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// A thumbnail or icon of a file, as Explorer would draw it.
unsafe fn picture(path: &str, side: i32) -> Option<HBITMAP> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None::<&IBindCtx>).ok()?;
        item.GetImage(SIZE { cx: side, cy: side }, SIIGBF_RESIZETOFIT).ok()
    }
}

unsafe fn blit(dc: HDC, bmp: HBITMAP, x: i32, y: i32) {
    unsafe {
        let mut b = BITMAP::default();
        GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some((&mut b as *mut BITMAP).cast()));
        let mem = CreateCompatibleDC(Some(dc));
        SelectObject(mem, bmp.into());
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = AlphaBlend(dc, x, y, b.bmWidth, b.bmHeight, mem, 0, 0, b.bmWidth, b.bmHeight, blend);
        let _ = DeleteDC(mem);
        let _ = DeleteObject(bmp.into());
    }
}

unsafe fn words(dc: HDC, s: &str, mut r: RECT, how: DRAW_TEXT_FORMAT) {
    unsafe {
        let mut t: Vec<u16> = s.encode_utf16().collect();
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00FF_F4F4));
        DrawTextW(dc, &mut t, &mut r, how | DT_NOPREFIX);
    }
}

unsafe fn clear(dc: HDC, w_: i32, h: i32) {
    unsafe {
        let b = CreateSolidBrush(COLORREF(0x0040_2430));
        FillRect(dc, &RECT { left: 0, top: 0, right: w_, bottom: h }, b);
        let _ = DeleteObject(b.into());
    }
}

/// Newest first.
fn newest(folder: &PathBuf) -> Vec<(SystemTime, String)> {
    let mut all: Vec<(SystemTime, String)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path().to_string_lossy().into_owned();
            let unfinished = [".crdownload", ".part", ".tmp", ".ini"].iter().any(|x| path.ends_with(x));
            (!unfinished).then_some((e.metadata().ok()?.modified().ok()?, path))
        })
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all
}

unsafe fn list(win: HWND, items: &[String], x: i32, bottom: i32) {
    unsafe {
        let h = ROW * items.len() as i32;
        // Slide up into place.
        for step in 1..=6 {
            let _ = SetWindowPos(win, Some(HWND_TOPMOST), x, bottom - h * step / 6, 300, h * step / 6, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let dc = GetDC(Some(win));
            clear(dc, 300, h);
            for (i, path) in items.iter().enumerate() {
                let y = i as i32 * ROW;
                if let Some(bmp) = picture(path, 32) {
                    blit(dc, bmp, 8, y + 6);
                }
                let name = path.rsplit('\\').next().unwrap_or(path);
                words(dc, name, RECT { left: 48, top: y, right: 292, bottom: y + ROW }, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
            }
            ReleaseDC(Some(win), dc);
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
    }
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        let _ = OleInitialize(None);
        TID.store(GetCurrentThreadId(), Relaxed);
        let _hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys), None, 0);
        let make = |label: PCWSTR, w_: i32, h: i32, style: u32| CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), label, WS_POPUP | WINDOW_STYLE(style), 0, 0, w_, h, None, None, None, None).unwrap_or_default();
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let sw = GetSystemMetrics(SM_CXSCREEN);
        // 0x301: clickable, centred both ways.
        let button = make(w!("Files"), 56, 34, 0x301);
        let _ = SetWindowPos(button, None, 8, sh - 86, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        DragAcceptFiles(button, true);
        crate::art::darken(button);
        let shelf = make(w!(""), 300, ROW, 0x100);
        let look = make(w!(""), 820, 620, 0x100);
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
        let downloads = home.join("Downloads");
        let pin = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("smooth-fan.txt");
        let mut folder = std::fs::read_to_string(&pin).map_or_else(|_| downloads.clone(), PathBuf::from);
        let mut items: Vec<String> = vec![];
        let mut seen = SystemTime::now();
        // Where a row was pressed, and seconds until the shelf closes by itself (0: stays).
        let (mut press, mut close): (Option<(usize, POINT)>, u32) = (None, 0);
        SetTimer(None, 0, 500, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            match m.message {
                WM_LBUTTONDOWN if m.hwnd == button => {
                    let mut from = POINT::default();
                    let _ = GetCursorPos(&mut from);
                    let mut moved = false;
                    let mut r = RECT::default();
                    let _ = GetWindowRect(button, &mut r);
                    while GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 {
                        let mut c = POINT::default();
                        let _ = GetCursorPos(&mut c);
                        moved |= (c.x - from.x).abs() + (c.y - from.y).abs() > 6;
                        if moved {
                            let _ = SetWindowPos(button, None, r.left + c.x - from.x, r.top + c.y - from.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                        }
                        std::thread::sleep(std::time::Duration::from_millis(15));
                    }
                    if moved {
                        continue;
                    }
                    if IsWindowVisible(shelf).as_bool() {
                        let _ = ShowWindow(shelf, SW_HIDE);
                    } else {
                        items = newest(&folder).into_iter().take(8).map(|f| f.1).collect();
                        close = 0;
                        let mut at = RECT::default();
                        let _ = GetWindowRect(button, &mut at);
                        list(shelf, &items, at.left, at.top - 4);
                    }
                }
                // Drop a folder on the button to pin it.
                WM_DROPFILES => {
                    let drop = HDROP(m.wParam.0 as *mut _);
                    let mut b = [0u16; 1024];
                    let n = DragQueryFileW(drop, 0, Some(&mut b)) as usize;
                    DragFinish(drop);
                    let path = PathBuf::from(String::from_utf16_lossy(&b[..n]));
                    if path.is_dir() {
                        let _ = std::fs::write(&pin, path.to_string_lossy().as_bytes());
                        folder = path;
                    }
                }
                WM_LBUTTONDOWN if m.hwnd == shelf => {
                    let mut c = POINT::default();
                    let _ = GetCursorPos(&mut c);
                    press = Some((((m.lParam.0 >> 16) as i16 as i32 / ROW) as usize, c));
                    let _ = SetCapture(shelf);
                }
                WM_MOUSEMOVE if m.hwnd == shelf => {
                    let mut c = POINT::default();
                    let _ = GetCursorPos(&mut c);
                    if let Some((i, from)) = press.filter(|p| (c.x - p.1.x).abs() + (c.y - p.1.y).abs() > 6) {
                        let _ = (from, ReleaseCapture());
                        press = None;
                        if let Some(path) = items.get(i) {
                            let item: windows::core::Result<IShellItem> = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None::<&IBindCtx>);
                            if let Ok(data) = item.and_then(|it| it.BindToHandler::<_, IDataObject>(None::<&IBindCtx>, &BHID_DataObject)) {
                                let _ = SHDoDragDrop(Some(shelf), &data, None::<&IDropSource>, DROPEFFECT_COPY);
                            }
                        }
                    }
                }
                WM_LBUTTONUP if m.hwnd == shelf => {
                    let _ = ReleaseCapture();
                    if let Some(path) = press.take().and_then(|p| items.get(p.0)) {
                        let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
                        let _ = ShowWindow(shelf, SW_HIDE);
                    }
                }
                WM_RBUTTONDOWN => {
                    let _ = ShowWindow(m.hwnd, SW_HIDE);
                    SHOWING.store(false, Relaxed);
                }
                x if x == WM_APP + 1 => {
                    if SHOWING.swap(false, Relaxed) {
                        let _ = ShowWindow(look, SW_HIDE);
                        continue;
                    }
                    // Copy the selected file to find out which it is.
                    let key = |vk: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
                    SendInput(&[key(VK_CONTROL, false), key(VK_C, false), key(VK_C, true), key(VK_CONTROL, true)], size_of::<INPUT>() as i32);
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    let mut path = String::new();
                    if OpenClipboard(Some(look)).is_ok() {
                        if let Ok(h) = GetClipboardData(15) {
                            let mut b = [0u16; 1024];
                            let n = DragQueryFileW(HDROP(h.0), 0, Some(&mut b)) as usize;
                            path = String::from_utf16_lossy(&b[..n]);
                        }
                        let _ = CloseClipboard();
                    }
                    if path.is_empty() {
                        continue;
                    }
                    let _ = SetWindowPos(look, Some(HWND_TOPMOST), (sw - 820) / 2, (sh - 620) / 2, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    let dc = GetDC(Some(look));
                    clear(dc, 820, 620);
                    words(dc, &path, RECT { left: 12, top: 8, right: 808, bottom: 32 }, DT_SINGLELINE | DT_END_ELLIPSIS);
                    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
                    let body = RECT { left: 16, top: 40, right: 804, bottom: 610 };
                    if ["txt", "md", "json", "py", "rs", "js", "cpp", "h", "log", "csv", "ini", "html", "css", "yml", "toml"].contains(&ext.as_str()) {
                        let text: String = std::fs::read_to_string(&path).unwrap_or_default().chars().take(4000).collect();
                        words(dc, &text, body, DT_WORDBREAK);
                    } else if let Some(bmp) = picture(&path, 560) {
                        let mut b = BITMAP::default();
                        GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some((&mut b as *mut BITMAP).cast()));
                        blit(dc, bmp, 410 - b.bmWidth / 2, 325 - b.bmHeight / 2);
                    }
                    ReleaseDC(Some(look), dc);
                    SHOWING.store(true, Relaxed);
                }
                WM_TIMER => {
                    if let Some(d) = crate::dock::get(1) {
                        let _ = SetWindowPos(button, Some(HWND_TOPMOST), d.left + 2, d.top + 2, d.right - d.left - 4, d.bottom - d.top - 4, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    } else {
                        let _ = ShowWindow(button, SW_HIDE);
                    }
                    if close > 0 {
                        close -= 1;
                        if close == 0 && press.is_none() {
                            let _ = ShowWindow(shelf, SW_HIDE);
                        }
                    }
                    if POP.load(Relaxed) {
                        if let Some((time, path)) = newest(&downloads).into_iter().next().filter(|f| f.0 > seen) {
                            seen = time;
                            items = vec![path];
                            close = 16;
                            list(shelf, &items, sw - 320, sh - 90);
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
