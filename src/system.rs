//! Single-instance check and the "Start with Windows" registry entry.
use std::io;
use windows::{core::w, Win32::{Foundation::*, System::Threading::CreateMutexW, UI::Input::KeyboardAndMouse::*, UI::WindowsAndMessaging::*}};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "PhoneSink";

/// The mutex is never closed, so it lasts exactly as long as the process.
pub fn already_running() -> bool {
    unsafe {
        let mutex = CreateMutexW(None, false, w!("Local\\PhoneSinkSingleInstance"));
        mutex.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS
    }
}

pub fn show_running() {
    unsafe {
        if let Ok(window) = FindWindowW(w!("NativeWindowsGuiWindow"), w!("Phone Sink")) {
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetForegroundWindow(window);
        }
    }
}

pub fn starts_with_windows() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .and_then(|k| k.get_value::<String, _>(NAME))
        .is_ok()
}

pub fn set_start_with_windows(on: bool) -> io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
    if on {
        let exe = std::env::current_exe()?;
        key.set_value(NAME, &format!("\"{}\" --tray", exe.display()))
    } else {
        key.delete_value(NAME)
    }
}

/// Ctrl+Alt+P from anywhere. Runs its own message loop on a background thread.
pub fn watch_hotkey(on_press: impl Fn() + Send + 'static) {
    std::thread::spawn(move || unsafe {
        if let Err(e) = RegisterHotKey(HWND::default(), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'P' as u32) {
            return crate::log::write(&format!("Hotkey unavailable: {e}"));
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                on_press();
            }
        }
    });
}
