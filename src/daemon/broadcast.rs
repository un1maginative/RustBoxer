//! Mirrors input between opted-in custom sources while the hold control is down.
//! Hold control: `hold button 8` or `hold key 133` in ~/.config/rustboxer/hold.conf
use super::blocklist::is_blocked_title;
use crate::{common::types::SourceIdentity, config::profile::CustomWindowRule};
use eframe::egui;
use std::{
    collections::HashMap,
    error::Error,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use x11rb::{
    CURRENT_TIME,
    connection::Connection,
    protocol::{
        Event,
        shape::{self, ConnectionExt as _},
        xinput::{self, ConnectionExt as _, XIEventMask},
        xproto::*,
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

type Res<T> = Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Clone)]
struct Client {
    win: u32,
    display: Option<String>,
}

/// (window, nested display), refreshed by the daemon loop
pub type Targets = Arc<Mutex<Vec<(u32, Option<String>)>>>;
type Control = (bool, u8);

fn config_path() -> String {
    std::env::var("HOME").unwrap_or_default() + "/.config/rustboxer/hold.conf"
}

fn hold_control() -> Control {
    let text = std::fs::read_to_string(config_path()).unwrap_or_default();
    text.lines()
        .find_map(|l| match l.split_whitespace().collect::<Vec<_>>()[..] {
            ["hold", kind, code] => Some((kind == "button", code.parse().ok()?)),
            _ => None,
        })
        .unwrap_or((true, 8))
}

fn toggle_mode() -> bool {
    std::fs::read_to_string(config_path())
        .unwrap_or_default()
        .lines()
        .any(|l| l == "mode toggle")
}

fn save(key: &str, value: &str) -> std::io::Result<()> {
    let path = config_path();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    if let Some(dir) = std::path::Path::new(&path).parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, with_line(&text, key, value))
}

fn with_line(text: &str, key: &str, value: &str) -> String {
    let mut out: String = text
        .lines()
        .filter(|l| l.split_whitespace().next() != Some(key))
        .map(|l| format!("{l}\n"))
        .collect();
    out += &format!("{key} {value}\n");
    out
}

/// Left click and the scroll wheel are too easy to hit by accident
fn bindable((button, code): Control) -> bool {
    !(button && (code == 1 || (4..=7).contains(&code)))
}

/// Block until the next bindable key or button, then save it
fn capture_hold() -> Res<()> {
    let (c, n) = x11rb::connect(None)?;
    let root = c.setup().roots[n].root;
    c.xinput_xi_query_version(2, 2)?.reply()?;
    let mask = XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_BUTTON_PRESS;
    c.xinput_xi_select_events(
        root,
        &[xinput::EventMask {
            deviceid: 1,
            mask: vec![mask],
        }],
    )?
    .check()?;
    let ctl = loop {
        let ctl = match c.wait_for_event()? {
            Event::XinputRawKeyPress(e) => (false, e.detail as u8),
            Event::XinputRawButtonPress(e) => (true, e.detail as u8),
            _ => continue,
        };
        if bindable(ctl) {
            break ctl;
        }
    };
    let kind = if ctl.0 { "button" } else { "key" };
    save("hold", &format!("{kind} {}", ctl.1))?;
    Ok(())
}

static CAPTURING: AtomicBool = AtomicBool::new(false);

/// Manager-side control; the daemon picks the new binding up from the config file
pub fn rebind_ui(ui: &mut egui::Ui) {
    let (button, code) = hold_control();
    ui.horizontal(|ui| {
        ui.label(format!(
            "Input Broadcast: {} {code}",
            if button { "mouse button" } else { "keycode" }
        ));
        let busy = CAPTURING.load(Ordering::SeqCst);
        let label = if busy {
            "press a key or side button…"
        } else {
            "Rebind"
        };
        if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
            CAPTURING.store(true, Ordering::SeqCst);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                if let Err(e) = capture_hold() {
                    tracing::error!(error = %e, "Rebind failed");
                }
                CAPTURING.store(false, Ordering::SeqCst);
                ctx.request_repaint();
            });
        }
    });
    let mut toggle = toggle_mode();
    if ui
        .checkbox(&mut toggle, "Toggle (press to start, press again to stop)")
        .changed()
        && let Err(e) = save("mode", if toggle { "toggle" } else { "hold" })
    {
        tracing::error!(error = %e, "Failed to save broadcast mode");
    }
}

/// Only opted-in custom sources; blocklisted games are never targets
pub fn select_targets(
    sources: &HashMap<u32, Option<SourceIdentity>>,
    rules: &[CustomWindowRule],
) -> Vec<(u32, Option<String>)> {
    sources
        .iter()
        .filter_map(|(win, identity)| {
            let identity = identity.as_ref().filter(|i| i.kind.is_custom())?;
            let rule = rules
                .iter()
                .find(|r| r.broadcast && r.alias == identity.name)?;
            Some((*win, rule.broadcast_display.clone()))
        })
        .collect()
}

const INDICATOR_NAME: &str = "RustBoxer broadcast indicator";
const INDICATOR_TEXT: &[u8] = b"BROADCASTING";

/// Small always-on-top badge that never takes focus or clicks
struct Indicator {
    win: u32,
    gc: u32,
    shown: bool,
}

impl Indicator {
    fn new(c: &RustConnection, screen: &Screen) -> Res<Self> {
        let (win, gc, font) = (c.generate_id()?, c.generate_id()?, c.generate_id()?);
        let red = c
            .alloc_color(screen.default_colormap, 0xc000, 0x1000, 0x1000)?
            .reply()?
            .pixel;
        let aux = CreateWindowAux::new()
            .background_pixel(red)
            .override_redirect(1)
            .event_mask(EventMask::EXPOSURE);
        c.create_window(
            0,
            win,
            screen.root,
            16,
            16,
            130,
            28,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &aux,
        )?
        .check()?;
        c.change_property(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            8,
            INDICATOR_NAME.len() as u32,
            INDICATOR_NAME.as_bytes(),
        )?;
        // An empty input region lets clicks pass through to whatever is underneath
        c.shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            ClipOrdering::UNSORTED,
            win,
            0,
            0,
            &[],
        )?
        .check()?;
        c.open_font(font, b"fixed")?.check()?;
        let values = CreateGCAux::new()
            .foreground(screen.white_pixel)
            .background(red)
            .font(font);
        c.create_gc(gc, win, &values)?.check()?;
        Ok(Self {
            win,
            gc,
            shown: false,
        })
    }

    fn draw(&self, c: &RustConnection) -> Res<()> {
        c.image_text8(self.win, self.gc, 29, 18, INDICATOR_TEXT)?;
        c.flush()?;
        Ok(())
    }

    fn set(&mut self, c: &RustConnection, live: bool) -> Res<()> {
        if live {
            // Raise on every event so a newly focused game does not bury it
            let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
            c.configure_window(self.win, &above)?;
        }
        if live != self.shown {
            if live {
                c.map_window(self.win)?;
            } else {
                c.unmap_window(self.win)?;
            }
            self.shown = live;
        }
        c.flush()?;
        Ok(())
    }
}

pub fn start() -> Targets {
    let targets = Targets::default();
    let shared = targets.clone();
    std::thread::spawn(move || {
        if let Err(e) = run(shared) {
            tracing::error!(error = %e, "Input broadcaster stopped");
        }
    });
    targets
}

/// A window whose title cannot be read is treated as blocked
fn is_blocked(c: &RustConnection, win: u32) -> bool {
    title(c, win).map_or(true, |t| is_blocked_title(&t))
}

fn atom(c: &RustConnection, name: &str) -> Res<u32> {
    Ok(c.intern_atom(false, name.as_bytes())?.reply()?.atom)
}

fn title(c: &RustConnection, win: u32) -> Res<String> {
    let mut p = c
        .get_property(
            false,
            win,
            atom(c, "_NET_WM_NAME")?,
            atom(c, "UTF8_STRING")?,
            0,
            256,
        )?
        .reply()?;
    if p.value.is_empty() {
        p = c
            .get_property(false, win, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 256)?
            .reply()?;
    }
    Ok(String::from_utf8_lossy(&p.value).into_owned())
}

fn active(c: &RustConnection, root: u32) -> Res<u32> {
    let p = c
        .get_property(
            false,
            root,
            atom(c, "_NET_ACTIVE_WINDOW")?,
            AtomEnum::WINDOW,
            0,
            1,
        )?
        .reply()?;
    Ok(p.value32().and_then(|mut v| v.next()).unwrap_or(0))
}

/// Where the pointer sits inside a window, as fractions; None if outside it.
fn fraction(x: i16, y: i16, w: u16, h: u16) -> Option<(f32, f32)> {
    let inside = x >= 0 && y >= 0 && (x as i32) < w as i32 && (y as i32) < h as i32;
    inside.then(|| (x as f32 / w as f32, y as f32 / h as f32))
}

struct Out {
    nested: HashMap<String, (RustConnection, usize)>,
}

impl Out {
    fn emit(
        &mut self,
        main: &RustConnection,
        t: &Client,
        ctl: Control,
        down: bool,
        at: Option<(f32, f32)>,
        mods: KeyButMask,
    ) -> Res<()> {
        let (button, code) = ctl;
        let kind = match (button, down) {
            (false, true) => KEY_PRESS_EVENT,
            (false, false) => KEY_RELEASE_EVENT,
            (true, true) => BUTTON_PRESS_EVENT,
            (true, false) => BUTTON_RELEASE_EVENT,
        };
        match &t.display {
            None => {
                let g = main.get_geometry(t.win)?.reply()?;
                let (fx, fy) = at.unwrap_or((0.5, 0.5));
                let (x, y) = ((g.width as f32 * fx) as i16, (g.height as f32 * fy) as i16);
                let r = main.translate_coordinates(t.win, g.root, x, y)?.reply()?;
                // key and button events share one layout
                let ev = KeyPressEvent {
                    response_type: kind,
                    detail: code,
                    sequence: 0,
                    time: CURRENT_TIME,
                    root: g.root,
                    event: t.win,
                    child: x11rb::NONE,
                    root_x: r.dst_x,
                    root_y: r.dst_y,
                    event_x: x,
                    event_y: y,
                    state: mods,
                    same_screen: true,
                };
                let mask = match kind {
                    KEY_PRESS_EVENT => EventMask::KEY_PRESS,
                    KEY_RELEASE_EVENT => EventMask::KEY_RELEASE,
                    BUTTON_PRESS_EVENT => EventMask::BUTTON_PRESS,
                    _ => EventMask::BUTTON_RELEASE,
                };
                main.send_event(true, t.win, mask, ev)?.check()?;
                main.flush()?;
            }
            Some(display) => {
                if !self.nested.contains_key(display) {
                    let (c, n) = x11rb::connect(Some(display))?;
                    // XTEST on the main display would feed back into our own listener
                    if c.setup().roots[n].root == main.setup().roots[0].root
                        && std::env::var("DISPLAY").is_ok_and(|d| {
                            d.trim_end_matches(".0") == display.trim_end_matches(".0")
                        })
                    {
                        return Err("xtest display must be the nested one, not your desktop".into());
                    }
                    self.nested.insert(display.clone(), (c, n));
                }
                if self.nested[display]
                    .0
                    .get_input_focus()
                    .ok()
                    .and_then(|r| r.reply().ok())
                    .is_none()
                {
                    self.nested.remove(display);
                    return Err("nested display went away; will reconnect on the next input".into());
                }
                let (c, n) = &self.nested[display];
                let s = &c.setup().roots[*n];
                if let (true, true, Some((fx, fy))) = (button, down, at) {
                    let (x, y) = (
                        (s.width_in_pixels as f32 * fx) as i16,
                        (s.height_in_pixels as f32 * fy) as i16,
                    );
                    c.xtest_fake_input(MOTION_NOTIFY_EVENT, 0, 0, s.root, x, y, 0)?
                        .check()?;
                }
                // ponytail: assumes nested and main displays share evdev keycodes
                c.xtest_fake_input(kind, code, 0, s.root, 0, 0, 0)?
                    .check()?;
                c.flush()?;
            }
        }
        Ok(())
    }
}

fn run(targets: Targets) -> Res<()> {
    let (c, n) = x11rb::connect(None)?;
    let root = c.setup().roots[n].root;
    c.xinput_xi_query_version(2, 2)?.reply()?;
    let mask = XIEventMask::RAW_KEY_PRESS
        | XIEventMask::RAW_KEY_RELEASE
        | XIEventMask::RAW_BUTTON_PRESS
        | XIEventMask::RAW_BUTTON_RELEASE;
    c.xinput_xi_select_events(
        root,
        &[xinput::EventMask {
            deviceid: 1,
            mask: vec![mask],
        }],
    )?
    .check()?; // 1 = all master devices

    let mut hold = hold_control();
    let mut live = false;
    let mut toggle = toggle_mode();
    let mut indicator = Indicator::new(&c, &c.setup().roots[n])?;
    let mut out = Out {
        nested: HashMap::new(),
    };
    let mut held: HashMap<Control, Vec<Client>> = HashMap::new();
    let mut down_keys: Vec<Control> = vec![]; // for ignoring key repeat
    loop {
        let (ctl, down) = match c.wait_for_event()? {
            Event::XinputRawKeyPress(e) => ((false, e.detail as u8), true),
            Event::XinputRawKeyRelease(e) => ((false, e.detail as u8), false),
            Event::XinputRawButtonPress(e) => ((true, e.detail as u8), true),
            Event::XinputRawButtonRelease(e) => ((true, e.detail as u8), false),
            Event::Expose(_) => {
                indicator.draw(&c)?;
                continue;
            }
            _ => continue,
        };
        let repeat = down && down_keys.contains(&ctl);
        down_keys.retain(|k| *k != ctl);
        if down {
            down_keys.push(ctl);
        }
        if repeat {
            continue;
        }

        let mut releases = vec![];
        // ponytail: re-reads a tiny file per input event; watch the file if it ever shows up in profiles
        let current = (hold_control(), toggle_mode());
        if current != (hold, toggle) {
            (hold, toggle) = current;
            live = false;
            releases = held.drain().collect();
        }
        if ctl == hold {
            // Toggle mode flips on press and ignores the release
            if down || !toggle {
                live = if toggle { !live } else { down };
                if !live {
                    releases.extend(held.drain()); // nothing stays stuck
                }
            }
        } else if !down {
            releases.extend(held.remove_entry(&ctl));
        }
        indicator.set(&c, live)?;
        let press = down && live && ctl != hold;
        if !press && releases.is_empty() {
            continue;
        }

        let focus = active(&c, root)?;
        let mods = c.query_pointer(root)?.reply()?.mask;
        let mut at = None;
        if let Ok(g) = c.get_geometry(focus)?.reply()
            && let Ok(p) = c.query_pointer(focus)?.reply()
        {
            at = fraction(p.win_x, p.win_y, g.width, g.height);
        }
        let clients: Vec<Client> = targets
            .lock()
            .unwrap()
            .iter()
            .filter(|(win, _)| !is_blocked(&c, *win))
            .map(|(win, display)| Client {
                win: *win,
                display: display.clone(),
            })
            .collect();
        if press && clients.iter().any(|k| k.win == focus) && !(ctl.0 && at.is_none()) {
            let others: Vec<Client> = clients.into_iter().filter(|k| k.win != focus).collect();
            for t in &others {
                if let Err(e) = out.emit(&c, t, ctl, true, at, mods) {
                    tracing::warn!(window = t.win, error = %e, "Broadcast failed");
                }
            }
            held.insert(ctl, others);
        }
        for (ctl, others) in releases {
            for t in &others {
                if let Err(e) = out.emit(&c, t, ctl, false, at, mods) {
                    tracing::warn!(window = t.win, error = %e, "Broadcast failed");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread::sleep, time::Duration};
    use x11rb::wrapper::ConnectionExt as _;

    #[test]
    fn targets_are_opted_in_custom_sources() {
        let rule: CustomWindowRule = serde_json::from_value(serde_json::json!({
            "alias": "Game", "broadcast": true
        }))
        .unwrap();
        let sources = HashMap::from([
            (1, Some(SourceIdentity::custom("Game"))),
            (2, Some(SourceIdentity::legacy("Game"))),
            (3, Some(SourceIdentity::custom("Browser"))),
            (4, None),
        ]);
        assert_eq!(select_targets(&sources, &[rule]), vec![(1, None)]);
    }

    #[test]
    fn saving_hold_keeps_other_lines() {
        assert_eq!(
            with_line("hold button 8\nslot send :1\n", "hold", "key 133"),
            "slot send :1\nhold key 133\n"
        );
        assert!(bindable((true, 9)) && !bindable((true, 1)) && !bindable((true, 4)));
    }

    /// Needs a bare X server; writes to $HOME/.config
    #[test]
    #[ignore]
    fn capture_saves_next_button() {
        let (c, n) = x11rb::connect(None).unwrap();
        let root = c.setup().roots[n].root;
        let t = std::thread::spawn(|| capture_hold().unwrap());
        sleep(Duration::from_millis(300));
        for (kind, code) in [(BUTTON_PRESS_EVENT, 9), (BUTTON_RELEASE_EVENT, 9)] {
            c.xtest_fake_input(kind, code, 0, root, 0, 0, 0)
                .unwrap()
                .check()
                .unwrap();
        }
        t.join().unwrap();
        assert_eq!(hold_control(), (true, 9));
        std::fs::remove_file(config_path()).unwrap();
    }

    /// Needs a bare X server; writes to $HOME/.config
    #[test]
    #[ignore]
    fn toggle_stays_on_until_pressed_again() {
        let (c, n) = x11rb::connect(None).unwrap();
        let root = c.setup().roots[n].root;
        let [a, b] = [0, 200].map(|x| {
            let w = c.generate_id().unwrap();
            let aux = CreateWindowAux::new().event_mask(EventMask::KEY_PRESS);
            c.create_window(
                0,
                w,
                root,
                x,
                0,
                100,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &aux,
            )
            .unwrap();
            c.map_window(w).unwrap();
            w
        });
        let net = atom(&c, "_NET_ACTIVE_WINDOW").unwrap();
        c.change_property32(PropMode::REPLACE, root, net, AtomEnum::WINDOW, &[a])
            .unwrap();
        c.flush().unwrap();
        save("mode", "toggle").unwrap();
        let t = start();
        *t.lock().unwrap() = vec![(a, None), (b, None)];
        let tap = |press, release, code| {
            for kind in [press, release] {
                c.xtest_fake_input(kind, code, 0, root, 0, 0, 0)
                    .unwrap()
                    .check()
                    .unwrap();
                sleep(Duration::from_millis(100));
            }
        };
        let badge_visible = || {
            c.query_tree(root)
                .unwrap()
                .reply()
                .unwrap()
                .children
                .iter()
                .any(|&w| {
                    title(&c, w).is_ok_and(|t| t == INDICATOR_NAME)
                        && c.get_window_attributes(w)
                            .unwrap()
                            .reply()
                            .is_ok_and(|a| a.map_state == MapState::VIEWABLE)
                })
        };
        sleep(Duration::from_millis(300));
        assert!(!badge_visible());
        tap(BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, 8); // on
        assert!(badge_visible());
        tap(KEY_PRESS_EVENT, KEY_RELEASE_EVENT, 11);
        tap(BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, 8); // off
        assert!(!badge_visible());
        tap(KEY_PRESS_EVENT, KEY_RELEASE_EVENT, 12);
        let mut got = vec![];
        while let Some(e) = c.poll_for_event().unwrap() {
            if let Event::KeyPress(k) = e
                && k.response_type & 0x80 != 0
            {
                got.push((k.event == b, k.detail));
            }
        }
        std::fs::remove_file(config_path()).unwrap();
        assert_eq!(got, vec![(true, 11)]);
    }

    /// Needs a bare X server and no hold.conf (hold = button 8)
    #[test]
    #[ignore]
    fn mirrors_while_held_and_never_to_blocked() {
        let (c, n) = x11rb::connect(None).unwrap();
        let root = c.setup().roots[n].root;
        let [a, b, eve] = [0, 200, 400].map(|x| {
            let w = c.generate_id().unwrap();
            let aux = CreateWindowAux::new().event_mask(EventMask::KEY_PRESS);
            c.create_window(
                0,
                w,
                root,
                x,
                0,
                100,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &aux,
            )
            .unwrap();
            c.map_window(w).unwrap();
            w
        });
        c.change_property8(
            PropMode::REPLACE,
            eve,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"EVE - Test",
        )
        .unwrap();
        let net = atom(&c, "_NET_ACTIVE_WINDOW").unwrap();
        c.change_property32(PropMode::REPLACE, root, net, AtomEnum::WINDOW, &[a])
            .unwrap();
        c.flush().unwrap();
        let t = start();
        *t.lock().unwrap() = vec![(a, None), (b, None), (eve, None)];
        let fake = |kind, code| {
            c.xtest_fake_input(kind, code, 0, root, 0, 0, 0)
                .unwrap()
                .check()
                .unwrap();
            sleep(Duration::from_millis(100));
        };
        sleep(Duration::from_millis(300));
        fake(BUTTON_PRESS_EVENT, 8);
        fake(KEY_PRESS_EVENT, 11);
        fake(KEY_RELEASE_EVENT, 11);
        fake(BUTTON_RELEASE_EVENT, 8);
        let mut got = vec![];
        while let Some(e) = c.poll_for_event().unwrap() {
            if let Event::KeyPress(k) = e
                && k.response_type & 0x80 != 0
            {
                got.push(k.event);
            }
        }
        assert_eq!(got, vec![b]);
    }
}
