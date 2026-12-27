use std::{fs, io::Write, path::PathBuf};
use windows::Win32::System::SystemInformation::GetLocalTime;

pub fn dir() -> PathBuf {
    let d = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("PhoneSink");
    let _ = fs::create_dir_all(&d);
    d
}

pub fn path() -> PathBuf {
    dir().join("phonesink.log")
}

/// Start over once the log passes 1 MB.
pub fn trim() {
    if fs::metadata(path()).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = fs::remove_file(path());
    }
}

pub fn write(msg: &str) {
    let t = unsafe { GetLocalTime() };
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path()) {
        let _ = writeln!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}  {msg}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        );
    }
}
