//! All Bluetooth work runs on this thread so the window never freezes.
use crate::{log, pairing};
use native_windows_gui::NoticeSender;
use std::{fs, sync::mpsc::*, time::{Duration, Instant}};
use windows::{core::{Result, HSTRING}, Devices::Enumeration::DeviceInformation, Media::Audio::*, Win32::System::Com::*};

pub enum Cmd { Refresh, Connect(usize), Disconnect, Scan, Pair(usize), Toggle, Quit }
pub enum Msg { Phones(Vec<String>, Option<usize>), Status(String), Found(Vec<String>), State(u8, String) }

fn find() -> Result<Vec<(String, HSTRING)>> {
    let selector = AudioPlaybackConnection::GetDeviceSelector()?;
    DeviceInformation::FindAllAsyncAqsFilter(&selector)?
        .get()?
        .into_iter()
        .map(|d| Ok((d.Name()?.to_string(), d.Id()?)))
        .collect()
}

fn open(id: &HSTRING) -> std::result::Result<AudioPlaybackConnection, String> {
    let err = |e: windows::core::Error| e.to_string();
    let c = AudioPlaybackConnection::TryCreateFromId(id).map_err(err)?;
    c.Start().map_err(err)?;
    let status = c.Open().and_then(|r| r.Status()).map_err(err)?;
    if status == AudioPlaybackConnectionOpenResultStatus::Success {
        Ok(c)
    } else {
        let _ = c.Close();
        Err(format!("{status:?}"))
    }
}

fn close(conn: &mut Option<AudioPlaybackConnection>) {
    if let Some(c) = conn.take() {
        let _ = c.Close();
    }
}

pub fn run(rx: Receiver<Cmd>, tx: Sender<Msg>, notice: NoticeSender) {
    if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() } {
        log::write(&format!("COM init failed: {e}"));
    }
    let saved = log::dir().join("phone.txt");
    let mut phones: Vec<(String, HSTRING)> = Vec::new();
    let mut target: Option<HSTRING> = None;
    let mut conn: Option<AudioPlaybackConnection> = None;
    let mut last = String::new();
    let mut first_connect = true;
    let mut recycle_at: Option<Instant> = None;
    let mut scanner: Option<pairing::Scanner> = None;
    let mut cmd = Ok(Cmd::Refresh);

    let send = |m: Msg| {
        let _ = tx.send(m);
        notice.notice();
    };
    // Report and log only when the status changes, so retries don't flood the log.
    let mut status = |s: String| {
        if s != last {
            log::write(&s);
            last = s.clone();
            send(Msg::Status(s));
        }
    };

    let mut shown = None;

    loop {
        let mut refresh_next = false;
        match cmd {
            Ok(Cmd::Refresh) => match find() {
                Ok(found) => {
                    phones = found;
                    let names: Vec<String> = phones.iter().map(|p| p.0.clone()).collect();
                    if !names.is_empty() {
                        log::write(&format!("Found: {names:?}"));
                    }
                    let want = fs::read_to_string(&saved).unwrap_or_default();
                    let index = phones.iter().position(|p| p.1.to_string() == want);
                    let auto = index.or((phones.len() == 1).then_some(0));
                    if target.is_none() {
                        target = auto.map(|i| phones[i].1.clone());
                    }
                    if phones.is_empty() {
                        status("No phone found. Pair it in Windows, then Refresh.".into());
                    }
                    send(Msg::Phones(names, auto.or((!phones.is_empty()).then_some(0))));
                }
                Err(e) => status(format!("Search failed: {e}")),
            },
            Ok(Cmd::Connect(i)) => {
                if let Some(p) = phones.get(i) {
                    close(&mut conn);
                    let _ = fs::write(&saved, p.1.to_string());
                    target = Some(p.1.clone());
                }
            }
            Ok(Cmd::Disconnect) => {
                target = None;
                close(&mut conn);
                status("Disconnected".into());
            }
            Ok(Cmd::Scan) => {
                scanner = None; // stop any earlier scan
                send(Msg::Found(Vec::new()));
                send(Msg::Status("Scanning... devices appear below".into()));
                match pairing::Scanner::start(tx.clone(), notice) {
                    Ok(s) => scanner = Some(s),
                    Err(e) => send(Msg::Status(format!("Scan failed: {e}"))),
                }
            }
            Ok(Cmd::Pair(i)) => {
                if let Some(d) = scanner.as_ref().and_then(|s| s.get(i)) {
                    send(Msg::Status("Pairing... watch your phone".into()));
                    match pairing::pair(&d) {
                        Ok(true) => {
                            send(Msg::Status("Paired. Pick it above and click Connect.".into()));
                            scanner = None;
                            send(Msg::Found(Vec::new()));
                            refresh_next = true;
                        }
                        Ok(false) => send(Msg::Status("Pairing did not complete".into())),
                        Err(e) => send(Msg::Status(format!("Pairing failed: {e}"))),
                    }
                }
            }
            Ok(Cmd::Toggle) => {
                if target.is_some() {
                    target = None;
                    close(&mut conn);
                    status("Disconnected".into());
                } else {
                    let want = fs::read_to_string(&saved).unwrap_or_default();
                    let pick = phones.iter().find(|p| p.1.to_string() == want).or(phones.first());
                    target = pick.map(|p| p.1.clone());
                }
            }
            Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }

        // The first connection after launch can be silent, so cycle it once it has settled.
        if recycle_at.is_some_and(|t| Instant::now() >= t) {
            recycle_at = None;
            log::write("Reconnecting once after startup");
            close(&mut conn);
            std::thread::sleep(Duration::from_secs(1));
        }

        // Connect, or reconnect if the link has dropped.
        if let Some(id) = &target {
            let up = conn.as_ref().is_some_and(|c| c.State().is_ok_and(|s| s == AudioPlaybackConnectionState::Opened));
            if !up {
                close(&mut conn);
                match open(id) {
                    Ok(c) => {
                        conn = Some(c);
                        status("Connected".into());
                        if first_connect {
                            first_connect = false;
                            recycle_at = Some(Instant::now() + Duration::from_secs(1));
                        }
                    }
                    Err(e) => status(format!("Waiting for phone ({e})")),
                }
            }
        }
        // 0 = off, 1 = waiting, 2 = connected. Drives the tray icon and tooltip.
        let state: u8 = if target.is_none() { 0 } else if conn.is_some() { 2 } else { 1 };
        if shown != Some(state) {
            shown = Some(state);
            let name = phones.iter().find(|p| target.as_ref() == Some(&p.1)).map(|p| p.0.clone());
            send(Msg::State(state, name.unwrap_or_default()));
        }
        cmd = if refresh_next { Ok(Cmd::Refresh) } else { rx.recv_timeout(Duration::from_secs(if recycle_at.is_some() { 1 } else { 5 })) };
        // Bluetooth may not be ready right after sign-in, so keep looking.
        if phones.is_empty() && matches!(cmd, Err(RecvTimeoutError::Timeout)) {
            cmd = Ok(Cmd::Refresh);
        }
    }
    close(&mut conn);
    log::write("Exited");
}
