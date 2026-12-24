//! Win32 glue: foreground window, paste, cursor/monitor geometry, clipboard
//! file lists and opening links externally.
//!
//! All of this replaces the PowerShell round-trips used by the Electron build
//! (which cost 370-460 ms per hotkey).

use std::path::PathBuf;

#[cfg(windows)]
mod imp {
    use std::path::PathBuf;
    use std::ptr;

    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT};
    use windows_sys::Win32::Graphics::Dwm::DwmFlush;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL, VK_V,
    };
    use windows_sys::Win32::UI::Shell::{DragQueryFileW, ShellExecuteW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetCursorPos, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
        IsIconic, IsWindow, IsWindowVisible, SetForegroundWindow, SetWindowDisplayAffinity,
        ShowWindow, SW_RESTORE, SW_SHOWNORMAL, WDA_EXCLUDEFROMCAPTURE,
    };

    const CF_HDROP: u32 = 15;
    const IMAGE_EXTENSIONS: [&str; 5] = [".png", ".jpg", ".jpeg", ".webp", ".bmp"];

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn foreground_window() -> isize {
        unsafe { GetForegroundWindow() as isize }
    }

    /// Register or remove the per-user autostart entry (`HKCU\...\Run`).
    pub fn set_autostart(enabled: bool) -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enabled {
            let exe = std::env::current_exe().map_err(|err| err.to_string())?;
            let value = format!("\"{}\" --background", exe.display());
            let output = std::process::Command::new("reg")
                .args([
                    "add",
                    key,
                    "/v",
                    "ShortcutAI",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &value,
                    "/f",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|err| err.to_string())?;
            if !output.status.success() {
                return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
            }
        } else {
            let output = std::process::Command::new("reg")
                .args(["delete", key, "/v", "ShortcutAI", "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|err| err.to_string())?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                if !stderr.contains("unable to find") && !stderr.contains("tidak dapat menemukan") {
                    return Err(stderr.trim().to_string());
                }
            }
        }
        Ok(())
    }

    /// Bring a window to the foreground so UI Automation can read browser page
    /// text and Chrome/Edge activate their accessibility tree.
    pub fn focus_window(hwnd: isize) -> bool {
        unsafe {
            let window = hwnd as HWND;
            if window.is_null() || IsWindow(window) == 0 {
                return false;
            }
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            let target_thread = GetWindowThreadProcessId(window, ptr::null_mut());
            let current_thread = GetCurrentThreadId();
            let attached = if target_thread != 0 && target_thread != current_thread {
                AttachThreadInput(current_thread, target_thread, 1) != 0
            } else {
                false
            };
            let focused = SetForegroundWindow(window) != 0;
            if attached {
                AttachThreadInput(current_thread, target_thread, 0);
            }
            focused
        }
    }

    /// Hide a window from BitBlt/PrintWindow captures (Windows 10 2004+).
    /// Used for the context capsule so it never appears in its own screenshot.
    pub fn flush_composition() -> bool {
        unsafe { DwmFlush() >= 0 }
    }

    pub fn exclude_from_capture(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            SetWindowDisplayAffinity(hwnd as HWND, WDA_EXCLUDEFROMCAPTURE);
        }
    }

    /// Find a visible top-level window of this process whose title contains
    /// `needle` (case-insensitive). Used to apply capture exclusion to the
    /// screen capsule viewport without depending on backend internals.
    pub fn find_window(pid: u32, needle: &str) -> Option<isize> {
        struct Search {
            pid: u32,
            needle: String,
            found: isize,
        }
        unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let search = &mut *(lparam as *mut Search);
            let mut owner = 0u32;
            GetWindowThreadProcessId(hwnd, &mut owner);
            if owner != search.pid || IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut buffer = [0u16; 256];
            let len = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
            if len > 0 {
                let title = String::from_utf16_lossy(&buffer[..len as usize]).to_lowercase();
                if title.contains(&search.needle) {
                    search.found = hwnd as isize;
                    return 0;
                }
            }
            1
        }
        let mut search = Search {
            pid,
            needle: needle.to_lowercase(),
            found: 0,
        };
        unsafe {
            EnumWindows(Some(callback), &mut search as *mut Search as LPARAM);
        }
        (search.found != 0).then_some(search.found)
    }

    pub fn cursor_position() -> (i32, i32) {
        let mut point = POINT { x: 0, y: 0 };
        unsafe {
            if GetCursorPos(&mut point) != 0 {
                (point.x, point.y)
            } else {
                (200, 200)
            }
        }
    }

    /// Work area (left, top, right, bottom) of the monitor under the point.
    pub fn work_area_at(x: i32, y: i32) -> (i32, i32, i32, i32) {
        unsafe {
            let point = POINT { x, y };
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            if monitor.is_null() {
                return (0, 0, 1920, 1080);
            }
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(monitor, &mut info) != 0 {
                (
                    info.rcWork.left,
                    info.rcWork.top,
                    info.rcWork.right,
                    info.rcWork.bottom,
                )
            } else {
                (0, 0, 1920, 1080)
            }
        }
    }

    pub fn paste_to_window(hwnd: isize) -> bool {
        unsafe {
            let window = hwnd as HWND;
            if window.is_null() || IsWindow(window) == 0 {
                return false;
            }

            // Attach input so SetForegroundWindow is allowed even when our
            // process is not the current foreground owner.
            let target_thread = GetWindowThreadProcessId(window, ptr::null_mut());
            let current_thread = GetCurrentThreadId();
            let attached = if target_thread != 0 && target_thread != current_thread {
                AttachThreadInput(current_thread, target_thread, 1) != 0
            } else {
                false
            };

            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
            std::thread::sleep(std::time::Duration::from_millis(80));

            let inputs = [
                key_input(VK_CONTROL, 0),
                key_input(VK_V, 0),
                key_input(VK_V, KEYEVENTF_KEYUP),
                key_input(VK_CONTROL, KEYEVENTF_KEYUP),
            ];
            let sent = SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );

            if attached {
                AttachThreadInput(current_thread, target_thread, 0);
            }
            sent == inputs.len() as u32
        }
    }

    unsafe fn key_input(key: u16, flags: u32) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    /// First image file present in the clipboard (Explorer Ctrl+C).
    pub fn clipboard_image_file() -> Option<PathBuf> {
        unsafe {
            if OpenClipboard(ptr::null_mut()) == 0 {
                return None;
            }

            let mut result = None;
            let handle = GetClipboardData(CF_HDROP);
            if !handle.is_null() {
                let count = DragQueryFileW(handle as isize as _, u32::MAX, ptr::null_mut(), 0);
                if count > 0 {
                    let mut buffer = vec![0u16; 1024];
                    let length = DragQueryFileW(
                        handle as isize as _,
                        0,
                        buffer.as_mut_ptr(),
                        buffer.len() as u32,
                    );
                    if length > 0 {
                        let path = String::from_utf16_lossy(&buffer[..length as usize]);
                        let lowered = path.to_ascii_lowercase();
                        if IMAGE_EXTENSIONS
                            .iter()
                            .any(|extension| lowered.ends_with(extension))
                        {
                            result = Some(PathBuf::from(path));
                        }
                    }
                }
            }

            CloseClipboard();
            result
        }
    }

    pub fn open_url(url: &str) -> bool {
        let operation = wide("open");
        let target = wide(url);
        unsafe {
            let result = ShellExecuteW(
                ptr::null_mut(),
                operation.as_ptr(),
                target.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            );
            result as isize > 32
        }
    }

    /// Open a folder in Explorer. Used by Settings → Tentang.
    pub fn open_folder(path: &std::path::Path) -> bool {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .is_ok()
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;

    pub fn foreground_window() -> isize {
        0
    }

    pub fn set_autostart(_enabled: bool) -> Result<(), String> {
        Ok(())
    }

    pub fn focus_window(_hwnd: isize) -> bool {
        false
    }

    pub fn flush_composition() -> bool {
        false
    }

    pub fn exclude_from_capture(_hwnd: isize) {}

    pub fn find_window(_pid: u32, _needle: &str) -> Option<isize> {
        None
    }

    pub fn cursor_position() -> (i32, i32) {
        (200, 200)
    }

    pub fn work_area_at(_x: i32, _y: i32) -> (i32, i32, i32, i32) {
        (0, 0, 1920, 1080)
    }

    pub fn paste_to_window(_hwnd: isize) -> bool {
        false
    }

    pub fn clipboard_image_file() -> Option<PathBuf> {
        None
    }

    pub fn open_url(_url: &str) -> bool {
        false
    }

    pub fn open_folder(_path: &std::path::Path) -> bool {
        false
    }
}

pub use imp::*;

/// Only http(s) and mailto are ever handed to the shell.
pub fn is_safe_external_url(url: &str) -> bool {
    let lowered = url.trim().to_ascii_lowercase();
    lowered.starts_with("https://")
        || lowered.starts_with("http://")
        || lowered.starts_with("mailto:")
}

pub fn open_external(url: &str) -> bool {
    if !is_safe_external_url(url) {
        return false;
    }
    open_url(url.trim())
}

/// Convenience wrapper used by the clipboard module.
pub fn image_file_from_clipboard() -> Option<PathBuf> {
    clipboard_image_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_url_scheme_is_checked() {
        assert!(is_safe_external_url("https://example.com"));
        assert!(is_safe_external_url("http://localhost:3000"));
        assert!(is_safe_external_url("mailto:a@b.c"));
        assert!(!is_safe_external_url("javascript:alert(1)"));
        assert!(!is_safe_external_url("file:///C:/Windows"));
        assert!(!is_safe_external_url("cmd:calc"));
    }
}
