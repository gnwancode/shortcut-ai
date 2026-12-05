//! Foreground / target window discovery and metadata.

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_NOTOPMOST,
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_RESTORE, WS_EX_TOOLWINDOW,
};

use crate::model::WindowInfo;

pub fn foreground_window() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

/// Bring a window to the foreground using the AttachThreadInput trick.
///
/// Only the development probe uses this; the production hotkey path already
/// runs against the foreground window and must not steal focus.
pub fn focus_window(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    unsafe {
        let window = hwnd as HWND;
        let target_thread = GetWindowThreadProcessId(window, std::ptr::null_mut());
        let current_thread = GetCurrentThreadId();
        let attached = if target_thread != 0 && target_thread != current_thread {
            AttachThreadInput(current_thread, target_thread, 1) != 0
        } else {
            false
        };

        ShowWindow(window, SW_RESTORE);
        BringWindowToTop(window);
        SetForegroundWindow(window);
        std::thread::sleep(std::time::Duration::from_millis(250));
        let focused = GetForegroundWindow() == window;

        if attached {
            AttachThreadInput(current_thread, target_thread, 0);
        }
        focused
    }
}

/// Development helper: temporarily raise a window above everything so BitBlt
/// can capture it in the probe without stealing focus.
pub fn set_topmost(hwnd: isize, topmost: bool) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        SetWindowPos(
            hwnd as HWND,
            if topmost {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            },
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn window_info(hwnd: isize) -> Option<WindowInfo> {
    if hwnd == 0 || unsafe { IsWindow(hwnd as HWND) } == 0 {
        return None;
    }

    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd as HWND, &mut pid) };
    if pid == 0 {
        return None;
    }

    let title = window_title(hwnd);
    let process_path = process_path(pid).unwrap_or_default();
    let app = process_path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_string();
    let app_name = friendly_app_name(&app);
    let (left, top, right, bottom) = window_bounds(hwnd)?;

    Some(WindowInfo {
        hwnd,
        pid,
        app,
        app_name,
        title,
        left,
        top,
        right,
        bottom,
    })
}

pub fn window_title(hwnd: isize) -> String {
    unsafe {
        let length = GetWindowTextLengthW(hwnd as HWND);
        if length <= 0 {
            return String::new();
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let copied = GetWindowTextW(hwnd as HWND, buffer.as_mut_ptr(), buffer.len() as i32);
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..copied as usize])
    }
}

fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buffer = vec![0u16; 1024];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok == 0 || size == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buffer[..size as usize]))
    }
}

fn window_bounds(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    unsafe {
        // Prefer the visible DWM frame (excludes the invisible resize border).
        let mut rect: RECT = std::mem::zeroed();
        let hr = DwmGetWindowAttribute(
            hwnd as HWND,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            &mut rect as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        );
        if hr < 0 {
            let mut fallback: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd as HWND, &mut fallback) == 0 {
                return None;
            }
            rect = fallback;
        }

        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return None;
        }
        Some((rect.left, rect.top, rect.right, rect.bottom))
    }
}

struct FindWindow {
    pid: Option<u32>,
    title: Option<String>,
    best_hwnd: isize,
    best_area: i64,
}

pub fn find_window_by_pid(pid: u32) -> Option<WindowInfo> {
    find(Some(pid), None)
}

pub fn find_window_by_title(title: &str) -> Option<WindowInfo> {
    find(None, Some(title.to_string()))
}

fn find(pid: Option<u32>, title: Option<String>) -> Option<WindowInfo> {
    let mut state = FindWindow {
        pid,
        title,
        best_hwnd: 0,
        best_area: 0,
    };

    unsafe {
        EnumWindows(Some(enum_window), &mut state as *mut FindWindow as LPARAM);
    }

    if state.best_hwnd == 0 {
        None
    } else {
        window_info(state.best_hwnd)
    }
}

unsafe extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> i32 {
    let state = &mut *(lparam as *mut FindWindow);

    if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return 1;
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if ex_style & WS_EX_TOOLWINDOW != 0 {
        return 1;
    }

    let hwnd_isize = hwnd as isize;
    let title = window_title(hwnd_isize);
    if title.trim().is_empty() {
        return 1;
    }

    if let Some(pid) = state.pid {
        let mut window_pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut window_pid);
        if window_pid != pid {
            return 1;
        }
    }
    if let Some(needle) = &state.title {
        if !title.to_lowercase().contains(&needle.to_lowercase()) {
            return 1;
        }
    }

    let Some((left, top, right, bottom)) = window_bounds(hwnd_isize) else {
        return 1;
    };
    let area = (right - left) as i64 * (bottom - top) as i64;
    if area > state.best_area {
        state.best_area = area;
        state.best_hwnd = hwnd_isize;
    }

    1
}

pub fn friendly_app_name(app: &str) -> String {
    let key = app.to_ascii_lowercase();
    let name = match key.as_str() {
        "chrome.exe" => "Google Chrome",
        "msedge.exe" => "Microsoft Edge",
        "firefox.exe" => "Mozilla Firefox",
        "brave.exe" => "Brave",
        "opera.exe" => "Opera",
        "code.exe" => "Visual Studio Code",
        "code - insiders.exe" => "Visual Studio Code Insiders",
        "notepad.exe" => "Notepad",
        "notepad++.exe" => "Notepad++",
        "explorer.exe" => "File Explorer",
        "excel.exe" => "Microsoft Excel",
        "winword.exe" => "Microsoft Word",
        "powerpnt.exe" => "Microsoft PowerPoint",
        "outlook.exe" => "Microsoft Outlook",
        "acrobat.exe" | "acroread.exe" => "Adobe Acrobat",
        "slack.exe" => "Slack",
        "discord.exe" => "Discord",
        "teams.exe" => "Microsoft Teams",
        "ms-teams.exe" => "Microsoft Teams",
        "windowsterminal.exe" => "Windows Terminal",
        "powershell.exe" => "PowerShell",
        "pwsh.exe" => "PowerShell",
        "cmd.exe" => "Command Prompt",
        "spotify.exe" => "Spotify",
        "figma.exe" => "Figma",
        "notion.exe" => "Notion",
        "obsidian.exe" => "Obsidian",
        "sublime_text.exe" => "Sublime Text",
        "idea64.exe" => "IntelliJ IDEA",
        "pycharm64.exe" => "PyCharm",
        "devenv.exe" => "Visual Studio",
        "logonui.exe" | "lockapp.exe" | "credentialui.exe" | "consent.exe" => "Windows",
        _ => app.trim_end_matches(".exe").trim_end_matches(".EXE"),
    };
    if name.is_empty() {
        "Unknown".to_string()
    } else {
        name.to_string()
    }
}
