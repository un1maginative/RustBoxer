# RustBoxer

A Linux multiboxing manager written in Rust: live window previews, hotkeys, profiles and opt-in input broadcasting.

RustBoxer is a fork of [EVE Preview Manager](https://github.com/h0lylag/EVE-Preview-Manager) by h0lylag.

## Features

- Floating, draggable previews of client windows
- Per-client and cycle group hotkeys
- Profiles with saved characters
- System tray icon and auto-minimize of inactive windows
- Custom sources, so other games can be previewed and switched
- Input broadcasting (keys and mouse buttons) while a hold control is down

## Input broadcasting

Only use broadcasting in games whose rules allow it. It is off by default, and EVE Online clients are always excluded.

1. Add each game on the **Custom Sources** tab.
2. Tick **Input Broadcast** for each one.
3. Leave **Nested display** empty to send directly to the window, or enter a nested X display (for example `:1` under gamescope) to deliver with XTEST.
4. Focus one of those clients and hold the control (default: mouse button 8).

Use **Rebind** on the same tab to change the hold control. It is global and saved in `~/.config/rustboxer/hold.conf`.

Limitations:

- Some games ignore directly sent input.
- Mirrored clicks land at the same relative position in each window.
- The focused game also receives the hold control.
- There is no on-screen indicator that broadcasting is active.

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

Settings are stored in `~/.config/rustboxer/`. To carry over an existing EVE Preview Manager setup:

```bash
mkdir -p ~/.config/rustboxer
cp ~/.config/eve-preview-manager/config.json ~/.config/rustboxer/
```

See [bindings.md](bindings.md) for preview controls and hotkeys.

## License

MIT. See `LICENSE`; the original copyright notice is retained.
