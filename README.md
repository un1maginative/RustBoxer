# RustBoxer

A Linux multiboxing manager written in Rust: live window previews, hotkeys, profiles and opt-in input broadcasting.

RustBoxer is a fork of [EVE Preview Manager](https://github.com/h0lylag/EVE-Preview-Manager) by h0lylag.

## Features

- Floating, draggable previews of client windows
- Per-client and cycle group hotkeys
- Profiles with saved clients
- System tray icon and auto-minimize of inactive windows
- Add any game or application as a source
- Input broadcasting (keys and mouse buttons) while a hold control is down

## Input broadcasting

Only use broadcasting in games whose rules allow it. It is off by default, and games on the built-in blocklist are always excluded.

1. Add each game on the **Custom Sources** tab.
2. Tick **Input Broadcast** for each one.
3. Leave **Nested display** empty to send directly to the window, or enter a nested X display (for example `:1` under gamescope) to deliver with XTEST.
4. Focus one of those clients and hold the control (default: mouse button 8).

A red **BROADCASTING** badge appears in the top-left corner of the screen while broadcasting is on.

Use **Rebind** on the **Hotkeys** tab to change the broadcast hotkey, and tick **Toggle** to switch broadcasting on and off with a press instead of holding. Both are global and saved in `~/.config/rustboxer/hold.conf`.

Limitations:

- Some games ignore directly sent input.
- Mirrored clicks land at the same relative position in each window.
- The focused game also receives the hold control.

## Requirements

- X11, or XWayland for the windows being managed. Broadcasting has only been tested on a virtual X display.
- OpenGL, fontconfig, dbus, libxkbcommon, libxcb.
- On native X11, previews may fight over stacking order or show offset images.

## Build

Use the Rust version in [rust-toolchain.toml](rust-toolchain.toml).

```bash
git clone https://github.com/un1maginative/RustBoxer.git
cd RustBoxer
cargo build --locked --release
./target/release/rustboxer
```

Settings are stored in `~/.config/rustboxer/`.

See [bindings.md](bindings.md) for preview controls and hotkeys.

## License

MIT. See `LICENSE`; the original copyright notice is retained.
