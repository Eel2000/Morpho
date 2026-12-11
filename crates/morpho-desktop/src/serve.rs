//! The preview server (docs/preview.md §2): the VS Code extension starts the
//! app's desktop binary with `MORPHO_PREVIEW=serve`, and instead of a window
//! it shows the app's `#[preview]` functions, headless, to the extension.
//!
//! - On start it prints `MORPHO_PREVIEW_PORT <port> <token>` and listens on
//!   127.0.0.1 only. The client's first message must carry the token.
//! - Messages are JSON, one per line, both ways (§2, "Server protocol").
//! - Each open preview is a session with its own thread, so its own
//!   runtime, look and state; frames are QOI, in base64, sent when
//!   something was drawn.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use morpho_core::env::Look;
use morpho_core::preview::{self, Preview, DEVICES};
use morpho_core::theme::Appearance;
use morpho_core::Size;
use morpho_skia::{PixelFormat, Renderer};
use serde_json::{json, Value};

use crate::qoi;

/// Where messages to the extension go.
#[derive(Clone)]
struct Out(Arc<Mutex<TcpStream>>);

impl Out {
    fn send(&self, message: Value) {
        let mut line = message.to_string();
        line.push('\n');
        let mut stream = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let _ = stream.write_all(line.as_bytes());
    }
}

/// What the panel asks of a session.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub device: Option<String>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub dark: Option<bool>,
    pub look: Option<Look>,
    pub font_scale: Option<f32>,
    /// Device pixels per logical pixel (the editor's, usually 2).
    pub scale: Option<f32>,
}

impl Settings {
    fn from_json(v: &Value) -> Settings {
        let f = |key: &str| v.get(key).and_then(Value::as_f64).map(|n| n as f32);
        Settings {
            device: v.get("device").and_then(Value::as_str).map(str::to_string),
            width: f("width"),
            height: f("height"),
            dark: v.get("dark").and_then(Value::as_bool),
            look: v.get("look").and_then(Value::as_str).and_then(look),
            font_scale: f("font_scale"),
            scale: f("scale"),
        }
    }

    /// Keeps what `other` sets.
    fn merge(&mut self, other: Settings) {
        let Settings {
            device,
            width,
            height,
            dark,
            look,
            font_scale,
            scale,
        } = other;
        if device.is_some() {
            self.device = device;
            // A device chosen after a size replaces it.
            self.width = None;
            self.height = None;
        }
        self.width = width.or(self.width);
        self.height = height.or(self.height);
        self.dark = dark.or(self.dark);
        self.look = look.or(self.look);
        self.font_scale = font_scale.or(self.font_scale);
        self.scale = scale.or(self.scale);
    }
}

fn look(name: &str) -> Option<Look> {
    match name {
        "material" => Some(Look::Material),
        "cupertino" => Some(Look::Cupertino),
        _ => None,
    }
}

fn look_name(look: Look) -> &'static str {
    match look {
        Look::Material => "material",
        Look::Cupertino => "cupertino",
    }
}

/// How a preview is shown: what it fixes itself wins over the panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolved {
    pub size: Size,
    pub dark: bool,
    pub look: Look,
    pub font_scale: f32,
    pub scale: f32,
}

pub fn resolve(p: &Preview, s: &Settings) -> Resolved {
    let default = &DEVICES[0];
    let own_device = p.device.and_then(preview::device);
    let panel_device = s.device.as_deref().and_then(preview::device);
    let device = own_device.or(panel_device).unwrap_or(default);
    let size = match (p.size, s.width.zip(s.height)) {
        (Some((w, h)), _) => Size::new(w, h),
        (None, Some((w, h))) if own_device.is_none() => Size::new(w, h),
        _ => Size::new(device.width, device.height),
    };
    let look = p
        .look
        .or(own_device.map(|d| d.look))
        .or(s.look)
        .unwrap_or(device.look);
    Resolved {
        size,
        dark: p.dark.or(s.dark).unwrap_or(false),
        look,
        font_scale: p.font_scale.or(s.font_scale).unwrap_or(1.0),
        scale: s.scale.unwrap_or(2.0).clamp(0.5, 4.0),
    }
}

/// Input for a session.
enum Msg {
    Pointer(String, f32, f32),
    Wheel(f32, f32, f32, f32),
    Back,
    Set(Settings),
    /// A task or a state changed on another thread.
    Wake,
    /// The panel closed it, or the extension went away.
    Close,
}

/// Runs the server until the process is stopped. Called by [`crate::run`]
/// when `MORPHO_PREVIEW=serve`.
pub fn serve() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("morpho preview: cannot listen");
    let port = listener.local_addr().expect("local address").port();
    let token = token();
    println!("MORPHO_PREVIEW_PORT {port} {token}");
    let _ = std::io::stdout().flush();
    eprintln!(
        "Morpho preview server: {} previews, port {port}",
        preview::all().len()
    );
    for stream in listener.incoming().flatten() {
        if let Err(e) = client(stream, &token) {
            eprintln!("morpho preview: {e}");
        }
    }
}

/// A random hex string: only the process that started us knows it.
fn token() -> String {
    let random = || {
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish()
    };
    format!("{:016x}{:016x}", random(), random())
}

/// Serves one connection until it closes; its sessions end with it.
fn client(stream: TcpStream, token: &str) -> std::io::Result<()> {
    stream.set_nodelay(true)?;
    let out = Out(Arc::new(Mutex::new(stream.try_clone()?)));
    let mut lines = BufReader::new(stream).lines();
    let hello: Value = match lines.next() {
        Some(line) => serde_json::from_str(&line?).unwrap_or(Value::Null),
        None => return Ok(()),
    };
    if hello["cmd"] != "hello" || hello["token"] != token {
        out.send(json!({"type": "error", "message": "bad token"}));
        return Ok(());
    }
    out.send(json!({"type": "hello", "version": env!("CARGO_PKG_VERSION")}));
    let previews = preview::all();
    let mut sessions: HashMap<u64, Sender<Msg>> = HashMap::new();
    for line in lines {
        let Ok(line) = line else { break };
        let message: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                out.send(json!({"type": "error", "message": e.to_string()}));
                continue;
            }
        };
        let session = message["session"].as_u64().unwrap_or(0);
        let to = |sessions: &HashMap<u64, Sender<Msg>>, msg: Msg| {
            if let Some(tx) = sessions.get(&session) {
                let _ = tx.send(msg);
            }
        };
        let num = |key: &str| message[key].as_f64().unwrap_or(0.0) as f32;
        match message["cmd"].as_str().unwrap_or("") {
            "list" => out.send(list(&previews)),
            "open" => {
                let index = message["preview"].as_u64().unwrap_or(u64::MAX) as usize;
                let Some(p) = previews.get(index).copied() else {
                    out.send(
                        json!({"type": "error", "session": session, "message": "no such preview"}),
                    );
                    continue;
                };
                let (tx, rx) = channel();
                let settings = Settings::from_json(&message);
                let wake = tx.clone();
                let out = out.clone();
                thread::Builder::new()
                    .name(format!("preview-{session}"))
                    .spawn(move || run_session(session, p, settings, rx, wake, out))?;
                sessions.insert(session, tx);
            }
            "close" => {
                if let Some(tx) = sessions.remove(&session) {
                    let _ = tx.send(Msg::Close);
                }
            }
            "pointer" => {
                let kind = message["kind"].as_str().unwrap_or("").to_string();
                to(&sessions, Msg::Pointer(kind, num("x"), num("y")));
            }
            "wheel" => to(
                &sessions,
                Msg::Wheel(num("x"), num("y"), num("dx"), num("dy")),
            ),
            "back" => to(&sessions, Msg::Back),
            "set" => to(&sessions, Msg::Set(Settings::from_json(&message))),
            other => {
                out.send(json!({"type": "error", "message": format!("unknown command `{other}`")}))
            }
        }
    }
    // The extension went away: its sessions end (the wake hook keeps each
    // channel open, so they are told).
    for tx in sessions.values() {
        let _ = tx.send(Msg::Close);
    }
    Ok(())
}

/// The `list` answer: every preview, and the devices.
fn list(previews: &[&'static Preview]) -> Value {
    let previews: Vec<Value> = previews
        .iter()
        .enumerate()
        .map(|(i, p)| {
            json!({
                "id": i,
                "component": p.component,
                "name": p.name,
                "function": p.function,
                "module": p.module,
                "file": p.file,
                "line": p.line,
                "device": p.device,
                "size": p.size.map(|(w, h)| [w, h]),
                "dark": p.dark,
                "look": p.look.map(look_name),
                "font_scale": p.font_scale,
            })
        })
        .collect();
    let devices: Vec<Value> = DEVICES
        .iter()
        .map(|d| {
            json!({"id": d.id, "name": d.name, "width": d.width, "height": d.height, "look": look_name(d.look)})
        })
        .collect();
    json!({"type": "list", "previews": previews, "devices": devices})
}

fn run_session(
    id: u64,
    p: &'static Preview,
    settings: Settings,
    rx: Receiver<Msg>,
    wake: Sender<Msg>,
    out: Out,
) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        session_loop(id, p, settings, &rx, wake, &out);
    }));
    if let Err(panic) = result {
        let message = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_else(|| "the preview panicked".into());
        out.send(json!({"type": "panic", "session": id, "message": message}));
    }
}

fn session_loop(
    id: u64,
    p: &'static Preview,
    mut settings: Settings,
    rx: &Receiver<Msg>,
    wake: Sender<Msg>,
    out: &Out,
) {
    let renderer = Renderer::new();
    let mut shown = resolve(p, &settings);
    morpho_core::env::set_look(shown.look);
    let mut ui = (p.build)(renderer.text());
    morpho_core::runtime::set_wake_hook(move || {
        let _ = wake.send(Msg::Wake);
    });
    let apply = |ui: &mut morpho_core::app::App, r: &Resolved| {
        morpho_core::env::set_look(r.look);
        ui.set_appearance(if r.dark {
            Appearance::Dark
        } else {
            Appearance::Light
        });
        ui.set_font_scale(r.font_scale);
        ui.set_scale(r.scale);
        ui.resize(r.size);
    };
    apply(&mut ui, &shown);
    let mut dirty = true;
    loop {
        if dirty || ui.needs_frame() {
            dirty = false;
            send_frame(id, &mut ui, &renderer, &shown, out);
        }
        let wait = if ui.needs_frame() {
            Duration::from_millis(16)
        } else {
            ui.wake_in()
                .map(Duration::from_secs_f64)
                .unwrap_or(Duration::from_secs(3600))
        };
        let first = match rx.recv_timeout(wait) {
            Ok(msg) => Some(msg),
            Err(RecvTimeoutError::Timeout) => {
                // A caret blink or a timer: draw if it asks.
                None
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        for msg in first.into_iter().chain(rx.try_iter()) {
            match msg {
                Msg::Pointer(kind, x, y) => match kind.as_str() {
                    "down" => ui.pointer_down(x, y),
                    "move" => ui.pointer_move(x, y),
                    "up" => ui.pointer_up(x, y),
                    _ => ui.pointer_cancel(),
                },
                Msg::Wheel(x, y, dx, dy) => ui.wheel(x, y, (0.0, 0.0), (dx, dy)),
                Msg::Back => {
                    ui.back();
                }
                Msg::Set(change) => {
                    settings.merge(change);
                    let next = resolve(p, &settings);
                    if next != shown {
                        shown = next;
                        apply(&mut ui, &shown);
                        dirty = true;
                    }
                }
                Msg::Wake => {}
                Msg::Close => return,
            }
        }
    }
}

fn send_frame(
    id: u64,
    ui: &mut morpho_core::app::App,
    renderer: &Renderer,
    shown: &Resolved,
    out: &Out,
) {
    let list = ui.frame();
    let width = (shown.size.width * shown.scale).round().max(1.0) as u32;
    let height = (shown.size.height * shown.scale).round().max(1.0) as u32;
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    renderer.render_into(
        &list,
        width as i32,
        height as i32,
        shown.scale,
        PixelFormat::Rgba8,
        &mut rgba,
        width as usize * 4,
    );
    let data = qoi::encode(&rgba, width, height);
    out.send(json!({
        "type": "frame",
        "session": id,
        "width": width,
        "height": height,
        "logical": [shown.size.width, shown.size.height],
        "dark": shown.dark,
        "look": look_name(shown.look),
        "data": qoi::base64(&data),
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview() -> Preview {
        fn build(text: std::rc::Rc<dyn morpho_core::text::TextSystem>) -> morpho_core::app::App {
            morpho_core::app::App::new(morpho_core::view::text("x"), text)
        }
        Preview {
            component: "row",
            name: "row_preview",
            function: "row_preview",
            module: "app",
            file: "src/row.rs",
            line: 1,
            device: None,
            size: None,
            dark: None,
            look: None,
            font_scale: None,
            build,
        }
    }

    #[test]
    fn the_panel_chooses_what_the_preview_leaves_open() {
        let p = preview();
        let r = resolve(&p, &Settings::default());
        assert_eq!(r.size, Size::new(412.0, 915.0));
        assert_eq!(
            (r.dark, r.look, r.font_scale, r.scale),
            (false, Look::Material, 1.0, 2.0)
        );
        let s = Settings {
            device: Some("iphone-15".into()),
            dark: Some(true),
            ..Settings::default()
        };
        let r = resolve(&p, &s);
        assert_eq!(r.size, Size::new(393.0, 852.0));
        assert_eq!((r.dark, r.look), (true, Look::Cupertino));
    }

    #[test]
    fn what_the_preview_fixes_wins() {
        let p = Preview {
            device: Some("iphone-se"),
            dark: Some(false),
            font_scale: Some(1.5),
            ..preview()
        };
        let s = Settings {
            device: Some("pixel-8".into()),
            dark: Some(true),
            look: Some(Look::Material),
            font_scale: Some(1.0),
            ..Settings::default()
        };
        let r = resolve(&p, &s);
        assert_eq!(r.size, Size::new(375.0, 667.0));
        assert_eq!(
            (r.dark, r.look, r.font_scale),
            (false, Look::Cupertino, 1.5)
        );
        let sized = Preview {
            size: Some((300.0, 100.0)),
            ..preview()
        };
        assert_eq!(resolve(&sized, &s).size, Size::new(300.0, 100.0));
    }

    #[test]
    fn a_new_device_replaces_a_free_size() {
        let mut s = Settings {
            width: Some(500.0),
            height: Some(300.0),
            ..Settings::default()
        };
        assert_eq!(resolve(&preview(), &s).size, Size::new(500.0, 300.0));
        s.merge(Settings {
            device: Some("iphone-se".into()),
            ..Settings::default()
        });
        assert_eq!(resolve(&preview(), &s).size, Size::new(375.0, 667.0));
    }

    #[test]
    fn a_session_draws_its_first_frame() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let reader = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).unwrap();
            serde_json::from_str::<Value>(&line).unwrap()
        });
        let out = Out(Arc::new(Mutex::new(TcpStream::connect(addr).unwrap())));
        let p: &'static Preview = Box::leak(Box::new(Preview {
            size: Some((40.0, 20.0)),
            ..preview()
        }));
        let (tx, rx) = channel();
        let wake = tx.clone();
        let session = thread::spawn(move || {
            run_session(
                7,
                p,
                Settings {
                    scale: Some(1.0),
                    ..Settings::default()
                },
                rx,
                wake,
                out,
            )
        });
        let frame = reader.join().unwrap();
        tx.send(Msg::Close).unwrap();
        session.join().unwrap();
        assert_eq!(frame["type"], "frame");
        assert_eq!(frame["session"], 7);
        assert_eq!(
            (frame["width"].as_u64(), frame["height"].as_u64()),
            (Some(40), Some(20))
        );
        assert!(frame["data"].as_str().unwrap().starts_with("cW9pZg")); // "qoif"
    }
}
