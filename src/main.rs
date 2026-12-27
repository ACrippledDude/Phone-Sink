#![windows_subsystem = "windows"] // no terminal window

mod bt;
mod log;
mod pairing;
mod system;

use bt::{Cmd, Msg};
use native_windows_gui as nwg;
use std::{fs, sync::mpsc::channel, thread};

#[derive(Default)]
struct Ui {
    window: nwg::Window,
    icons: [nwg::Icon; 4], // off, waiting, connected, app
    big: nwg::Font,
    bold: nwg::Font,
    status: nwg::Label,
    detail: nwg::Label,
    heading: [nwg::Label; 2],
    hint: nwg::Label,
    phones: nwg::ComboBox<String>,
    found: nwg::ComboBox<String>,
    connect: nwg::Button,
    disconnect: nwg::Button,
    refresh: nwg::Button,
    scan: nwg::Button,
    pair: nwg::Button,
    tray: nwg::TrayNotification,
    menu: nwg::Menu,
    show: nwg::MenuItem,
    m_connect: nwg::MenuItem,
    m_disconnect: nwg::MenuItem,
    startup: nwg::MenuItem,
    minimized: nwg::MenuItem,
    open_log: nwg::MenuItem,
    exit: nwg::MenuItem,
    notice: nwg::Notice,
}

fn min_flag() -> std::path::PathBuf {
    log::dir().join("start_minimized")
}

/// Windows loads icons from files, so write the built-in ones out first.
fn icon(name: &str, bytes: &[u8], out: &mut nwg::Icon) -> Result<(), nwg::NwgError> {
    let path = log::dir().join(name);
    let _ = fs::write(&path, bytes);
    nwg::Icon::builder().source_file(path.to_str()).build(out)
}

fn build(hidden: bool) -> Result<Ui, nwg::NwgError> {
    let mut u = Ui::default();
    icon("off.ico", include_bytes!("../assets/off.ico"), &mut u.icons[0])?;
    icon("wait.ico", include_bytes!("../assets/wait.ico"), &mut u.icons[1])?;
    icon("on.ico", include_bytes!("../assets/on.ico"), &mut u.icons[2])?;
    icon("app.ico", include_bytes!("../assets/app.ico"), &mut u.icons[3])?;
    nwg::Font::builder().family("Segoe UI Semibold").size(28).build(&mut u.big)?;
    nwg::Font::builder().family("Segoe UI Semibold").size(18).build(&mut u.bold)?;

    let mut flags = nwg::WindowFlags::WINDOW | nwg::WindowFlags::MINIMIZE_BOX;
    if !hidden {
        flags |= nwg::WindowFlags::VISIBLE;
    }
    nwg::Window::builder().title("Phone Sink").size((420, 360)).position((400, 250))
        .icon(Some(&u.icons[3])).flags(flags).build(&mut u.window)?;

    let w = &u.window;
    nwg::Label::builder().text("Starting...").font(Some(&u.big)).position((20, 16)).size((380, 40)).parent(w).build(&mut u.status)?;
    nwg::Label::builder().text("").position((20, 58)).size((380, 40)).parent(w).build(&mut u.detail)?;
    let [h0, h1] = &mut u.heading;
    for (label, text, y) in [(h0, "Your phone", 108), (h1, "Add a new device", 224)] {
        nwg::Label::builder().text(text).font(Some(&u.bold)).position((20, y)).size((380, 26)).parent(w).build(label)?;
    }
    nwg::ComboBox::builder().position((20, 138)).size((380, 28)).parent(w).build(&mut u.phones)?;
    nwg::ComboBox::builder().position((20, 254)).size((380, 28)).parent(w).build(&mut u.found)?;
    for (button, text, x, y) in [
        (&mut u.connect, "Connect", 20, 176), (&mut u.disconnect, "Disconnect", 149, 176), (&mut u.refresh, "Refresh", 278, 176),
        (&mut u.scan, "Scan for new", 20, 290), (&mut u.pair, "Pair", 149, 290),
    ] {
        nwg::Button::builder().text(text).position((x, y)).size((122, 32)).parent(w).build(button)?;
    }
    nwg::Label::builder().text("Ctrl+Alt+P connects or disconnects").position((20, 332)).size((380, 22)).parent(w).build(&mut u.hint)?;

    nwg::TrayNotification::builder().parent(w).icon(Some(&u.icons[0])).tip(Some("Phone Sink")).build(&mut u.tray)?;
    nwg::Menu::builder().popup(true).parent(w).build(&mut u.menu)?;
    for (item, text) in [
        (&mut u.show, "Show"), (&mut u.m_connect, "Connect"), (&mut u.m_disconnect, "Disconnect"),
        (&mut u.startup, "Start with Windows"), (&mut u.minimized, "Start minimized"),
        (&mut u.open_log, "Open log"), (&mut u.exit, "Exit"),
    ] {
        nwg::MenuItem::builder().text(text).parent(&u.menu).build(item)?;
    }
    u.startup.set_checked(system::starts_with_windows());
    u.minimized.set_checked(min_flag().exists());
    nwg::Notice::builder().parent(w).build(&mut u.notice)?;
    Ok(u)
}

fn main() {
    if system::already_running() {
        return system::show_running();
    }
    log::trim();
    log::write("Started");
    std::panic::set_hook(Box::new(|p| log::write(&format!("Crash: {p}"))));
    let hidden = min_flag().exists() || std::env::args().any(|a| a == "--tray");

    let ui = match nwg::init().and_then(|_| nwg::Font::set_global_family("Segoe UI")).and_then(|_| build(hidden)) {
        Ok(u) => u,
        Err(e) => return log::write(&format!("Window setup failed: {e}")),
    };

    let (cmd_tx, cmd_rx) = channel();
    let (msg_tx, msg_rx) = channel();
    let sender = ui.notice.sender();
    let worker = thread::spawn(move || bt::run(cmd_rx, msg_tx, sender));
    let hotkey_tx = cmd_tx.clone();
    system::watch_hotkey(move || {
        let _ = hotkey_tx.send(Cmd::Toggle);
    });

    let window = ui.window.handle;
    let tx = cmd_tx.clone();
    let handler = nwg::full_bind_event_handler(&window, move |event, _data, h| {
        use nwg::Event as E;
        let send = |c: Cmd| {
            let _ = tx.send(c);
        };
        let show = || {
            ui.window.set_visible(true);
            ui.window.restore();
        };
        let quit = || {
            ui.tray.set_visibility(false);
            nwg::stop_thread_dispatch();
        };
        match event {
            E::OnWindowClose if h == ui.window.handle => quit(),
            E::OnWindowMinimize if h == ui.window.handle => ui.window.set_visible(false),
            E::OnButtonClick if h == ui.connect.handle => {
                if let Some(i) = ui.phones.selection() {
                    send(Cmd::Connect(i));
                }
            }
            E::OnButtonClick if h == ui.disconnect.handle => send(Cmd::Disconnect),
            E::OnButtonClick if h == ui.refresh.handle => send(Cmd::Refresh),
            E::OnButtonClick if h == ui.scan.handle => send(Cmd::Scan),
            E::OnButtonClick if h == ui.pair.handle => {
                if let Some(i) = ui.found.selection() {
                    send(Cmd::Pair(i));
                }
            }
            E::OnMousePress(nwg::MousePressEvent::MousePressLeftUp) if h == ui.tray.handle => show(),
            E::OnContextMenu if h == ui.tray.handle => {
                let (x, y) = nwg::GlobalCursor::position();
                ui.menu.popup(x, y);
            }
            E::OnMenuItemSelected if h == ui.show.handle => show(),
            E::OnMenuItemSelected if h == ui.m_connect.handle => {
                if let Some(i) = ui.phones.selection() {
                    send(Cmd::Connect(i));
                }
            }
            E::OnMenuItemSelected if h == ui.m_disconnect.handle => send(Cmd::Disconnect),
            E::OnMenuItemSelected if h == ui.startup.handle => {
                if let Err(e) = system::set_start_with_windows(!ui.startup.checked()) {
                    log::write(&format!("Startup setting failed: {e}"));
                }
                ui.startup.set_checked(system::starts_with_windows());
            }
            E::OnMenuItemSelected if h == ui.minimized.handle => {
                let _ = if min_flag().exists() { fs::remove_file(min_flag()) } else { fs::write(min_flag(), "") };
                ui.minimized.set_checked(min_flag().exists());
            }
            E::OnMenuItemSelected if h == ui.open_log.handle => {
                let _ = std::process::Command::new("notepad").arg(log::path()).spawn();
            }
            E::OnMenuItemSelected if h == ui.exit.handle => quit(),
            E::OnNotice if h == ui.notice.handle => {
                for msg in msg_rx.try_iter() {
                    match msg {
                        Msg::Phones(names, selected) => {
                            ui.phones.set_collection(names);
                            ui.phones.set_selection(selected);
                        }
                        Msg::Status(s) => ui.detail.set_text(if s == "Connected" || s == "Disconnected" { "" } else { s.trim_start_matches("Waiting for phone ") }),
                        Msg::Found(names) => {
                            let keep = ui.found.selection().unwrap_or(0);
                            let selected = (keep < names.len()).then_some(keep);
                            ui.found.set_collection(names);
                            ui.found.set_selection(selected);
                        }
                        Msg::State(state, name) => {
                            let title = ["Disconnected", "Waiting for phone", "Connected"][state as usize];
                            ui.status.set_text(title);
                            ui.tray.set_icon(&ui.icons[state as usize]);
                            ui.tray.set_tip(&format!("Phone Sink: {title} {name}"));
                        }
                    }
                }
            }
            _ => {}
        }
    });

    nwg::dispatch_thread_events();
    let _ = cmd_tx.send(Cmd::Quit);
    let _ = worker.join();
    nwg::unbind_event_handler(&handler);
}
