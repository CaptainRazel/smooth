//! A narrow browser window on the right of the screen, for a search on the side.

use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW, SPI_GETWORKAREA, SWP_NOZORDER, SW_RESTORE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};

/// Where Brave is, if it is installed.
pub fn brave() -> Option<String> {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\brave.exe";
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|root| crate::util::reg_text(root, KEY, "")).filter(|p| std::path::Path::new(p).is_file())
}

/// The visible windows of Chromium browsers.
fn windows_now() -> Vec<isize> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let mut class = [0u16; 64];
            let n = GetClassNameW(h, &mut class) as usize;
            if IsWindowVisible(h).as_bool() && String::from_utf16_lossy(&class[..n]) == "Chrome_WidgetWin_1" {
                (*(l.0 as *mut Vec<isize>)).push(h.0 as isize);
            }
        }
        true.into()
    }
    let mut all: Vec<isize> = vec![];
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
    }
    all
}

/// Opens `url` in a window of its own and puts it along the right edge. Waits for the window, so call it on a
/// thread. A browser that is already running ignores where it is asked to open, so the window is moved after.
pub fn open(program: &str, url: &str) {
    let before = windows_now();
    crate::util::run(program, &format!("\"--app={url}\""), false);
    for _ in 0..50 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let Some(new) = windows_now().into_iter().find(|w| !before.contains(w)) else { continue };
        // Let the browser finish placing it first.
        std::thread::sleep(std::time::Duration::from_millis(250));
        unsafe {
            let mut area = RECT::default();
            if SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).is_err() {
                return;
            }
            let width = ((area.right - area.left) / 4).clamp(480, 800);
            let window = HWND(new as *mut _);
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetWindowPos(window, None, area.right - width, area.top, width, area.bottom - area.top, SWP_NOZORDER);
            let _ = SetForegroundWindow(window);
        }
        return;
    }
}
