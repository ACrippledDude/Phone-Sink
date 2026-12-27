# Phone Sink

A small Windows tray app, written in Rust, that plays your phone's audio through your PC over Bluetooth. Keep your headset on and still hear the videos on your phone.

## Features

- Connects to your paired phone and reconnects if the link drops
- Pairs new devices from the app window
- Tray icon showing connected, waiting or disconnected
- Global hotkey: **Ctrl+Alt+P** connects or disconnects
- Optional start with Windows and start minimized

## Requirements

- Windows 10 version 2004 or newer
- A Bluetooth adapter
- To build: [Rust](https://rustup.rs) and the Visual Studio C++ Build Tools

## Build and run

```
cargo build --release
.\target\release\phonesink.exe
```

## Usage

1. Pick your phone and click **Connect**. To pair a new one, make it discoverable, then click **Scan for new** and **Pair**.
2. Play something on your phone. It comes out of your Windows default output.

Closing the window quits the app. Minimizing sends it to the tray.

## Limitations

- Media audio only, no calls or microphone
- No output device selection inside the app

## Troubleshooting

The log is at `%LOCALAPPDATA%\PhoneSink\phonesink.log`, or right-click the tray icon and choose **Open log**.
