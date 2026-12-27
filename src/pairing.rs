//! Find unpaired Bluetooth devices and pair with one.
use crate::{bt::Msg, log};
use native_windows_gui::NoticeSender;
use std::sync::{mpsc::Sender, Arc, Mutex};
use windows::{
    core::{w, IInspectable, Result, HSTRING},
    Devices::{Bluetooth::BluetoothDevice, Enumeration::*},
    Foundation::TypedEventHandler,
    Win32::{Foundation::HWND, UI::WindowsAndMessaging::*},
};

#[derive(Default)]
struct Seen {
    named: Vec<DeviceInformation>,   // shown in the list, append-only
    unnamed: Vec<DeviceInformation>, // waiting for a name to arrive
}

/// A running scan. Dropping it stops the watcher.
pub struct Scanner {
    watcher: DeviceWatcher,
    seen: Arc<Mutex<Seen>>,
}

fn has_name(d: &DeviceInformation) -> bool {
    d.Name().is_ok_and(|n| !n.is_empty())
}

fn publish(named: &[DeviceInformation], tx: &Sender<Msg>, notice: NoticeSender) {
    let names = named.iter().map(|d| d.Name().unwrap_or_default().to_string()).collect();
    let _ = tx.send(Msg::Found(names));
    notice.notice();
}

impl Scanner {
    pub fn start(tx: Sender<Msg>, notice: NoticeSender) -> Result<Self> {
        let selector = BluetoothDevice::GetDeviceSelectorFromPairingState(false)?;
        let watcher = DeviceInformation::CreateWatcherAqsFilter(&selector)?;
        let seen = Arc::new(Mutex::new(Seen::default()));

        let (list, out) = (seen.clone(), tx.clone());
        watcher.Added(&TypedEventHandler::new(move |_: &Option<DeviceWatcher>, d: &Option<DeviceInformation>| {
            let Some(d) = d else { return Ok(()) };
            let mut seen = list.lock().unwrap();
            if has_name(d) {
                seen.named.push(d.clone());
                publish(&seen.named, &out, notice);
            } else {
                seen.unnamed.push(d.clone());
            }
            Ok(())
        }))?;

        let (list, out) = (seen.clone(), tx.clone());
        watcher.Updated(&TypedEventHandler::new(move |_: &Option<DeviceWatcher>, u: &Option<DeviceInformationUpdate>| {
            let Some(u) = u else { return Ok(()) };
            let id = u.Id()?;
            let mut seen = list.lock().unwrap();
            if let Some(i) = seen.unnamed.iter().position(|d| d.Id().is_ok_and(|x| x == id)) {
                seen.unnamed[i].Update(u)?;
                if has_name(&seen.unnamed[i]) {
                    let d = seen.unnamed.remove(i);
                    seen.named.push(d);
                    publish(&seen.named, &out, notice);
                }
            } else if let Some(d) = seen.named.iter().find(|d| d.Id().is_ok_and(|x| x == id)) {
                d.Update(u)?;
            }
            Ok(())
        }))?;

        watcher.EnumerationCompleted(&TypedEventHandler::new(move |_: &Option<DeviceWatcher>, _: &Option<IInspectable>| {
            let _ = tx.send(Msg::Status("Scan finished. Scan again if it's missing.".into()));
            notice.notice();
            Ok(())
        }))?;

        watcher.Start()?;
        Ok(Self { watcher, seen })
    }

    pub fn get(&self, index: usize) -> Option<DeviceInformation> {
        self.seen.lock().unwrap().named.get(index).cloned()
    }
}

impl Drop for Scanner {
    fn drop(&mut self) {
        let _ = self.watcher.Stop();
    }
}

pub fn pair(device: &DeviceInformation) -> Result<bool> {
    let custom = device.Pairing()?.Custom()?;
    let token = custom.PairingRequested(&TypedEventHandler::new(
        |_: &Option<DeviceInformationCustomPairing>, args: &Option<DevicePairingRequestedEventArgs>| {
            let Some(args) = args else { return Ok(()) };
            if args.PairingKind()? == DevicePairingKinds::ConfirmPinMatch {
                let text = HSTRING::from(format!("Does your phone show the code {}?", args.Pin()?));
                let answer = unsafe {
                    MessageBoxW(HWND::default(), &text, w!("Phone Sink pairing"), MB_YESNO | MB_ICONQUESTION | MB_TOPMOST)
                };
                if answer != IDYES {
                    return Ok(());
                }
            }
            args.Accept()
        },
    ))?;
    let result = custom
        .PairAsync(DevicePairingKinds::ConfirmOnly | DevicePairingKinds::ConfirmPinMatch)
        .and_then(|op| op.get());
    custom.RemovePairingRequested(token)?;
    let status = result?.Status()?;
    log::write(&format!("Pairing result: {status:?}"));
    Ok(status == DevicePairingResultStatus::Paired)
}
