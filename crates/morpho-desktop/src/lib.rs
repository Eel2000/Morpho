//! Desktop host for previews on Windows, macOS and Linux: a window that runs
//! an app with the same core and Skia renderer as the phones, driven by the
//! mouse. Not a shipping target.
//!
//! ```ignore
//! fn main() {
//!     morpho_desktop::run(my_app);   // fn my_app() -> impl View
//! }
//! ```
//!
//! It also serves the app's `#[preview]`s to the VS Code extension
//! ([`serve`], docs/preview.md).

mod qoi;
mod serve;

pub use serve::serve;

use std::{
    num::NonZeroU32,
    rc::Rc,
    time::{Duration, Instant},
};

use morpho_core::app::App;
use morpho_core::view::IntoRoot;
use morpho_core::Size;
use morpho_skia::{PixelFormat, Renderer};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

struct Host {
    ui: App,
    renderer: Renderer,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    /// Last cursor position, in logical pixels.
    cursor: (f32, f32),
}

impl Host {
    fn scale(&self) -> f32 {
        self.window
            .as_ref()
            .map_or(1.0, |w| w.scale_factor() as f32)
    }

    fn request_redraw_if_needed(&self) {
        if self.ui.needs_frame() {
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
    }

    fn redraw(&mut self) {
        let scale = self.scale();
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
            return;
        };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        surface.resize(w, h).expect("resize");
        self.ui.resize(Size::new(
            size.width as f32 / scale,
            size.height as f32 / scale,
        ));
        self.ui.set_scale(scale);
        let list = self.ui.frame();
        let mut buffer = surface.buffer_mut().expect("buffer");
        // Draw straight into the window buffer: little-endian BGRA bytes are
        // softbuffer's 0RGB words once the alpha byte is cleared.
        // SAFETY: a `[u32]` viewed as its bytes; u8 has no alignment needs.
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast::<u8>(), buffer.len() * 4)
        };
        let row_bytes = size.width as usize * 4;
        self.renderer.render_into(
            &list,
            size.width as i32,
            size.height as i32,
            scale,
            PixelFormat::Bgra8,
            bytes,
            row_bytes,
        );
        for px in buffer.iter_mut() {
            *px &= 0x00FF_FFFF;
        }
        buffer.present().expect("present");
        // A fling keeps asking for frames until it stops.
        self.request_redraw_if_needed();
    }
}

/// Sent through the event loop when another thread woke a task or sent a
/// value to a state.
#[derive(Debug)]
struct Wake;

impl ApplicationHandler<Wake> for Host {
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: Wake) {
        self.request_redraw_if_needed();
    }

    /// Idle: wake for the caret's next blink, if one shows.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.request_redraw_if_needed();
        event_loop.set_control_flow(match self.ui.wake_in() {
            Some(s) => ControlFlow::WaitUntil(Instant::now() + Duration::from_secs_f64(s)),
            None => ControlFlow::Wait,
        });
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let window = Rc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("Morpho")
                        // A phone-sized window by default.
                        .with_inner_size(LogicalSize::new(390.0, 760.0)),
                )
                .expect("create window"),
        );
        // Light or dark as the desktop is (unknown on some Linux desktops).
        if let Some(theme) = window.theme() {
            self.ui.set_appearance(appearance(theme));
        }
        let context = softbuffer::Context::new(window.clone()).expect("context");
        self.surface = Some(softbuffer::Surface::new(&context, window.clone()).expect("surface"));
        window.request_redraw();
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ThemeChanged(theme) => {
                self.ui.set_appearance(appearance(theme));
                self.request_redraw_if_needed();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = self.scale();
                self.cursor = (position.x as f32 / scale, position.y as f32 / scale);
                let (x, y) = self.cursor;
                self.ui.pointer_move(x, y);
                self.request_redraw_if_needed();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = self.cursor;
                match delta {
                    MouseScrollDelta::LineDelta(dx, dy) => {
                        self.ui.wheel(x, y, (dx, dy), (0.0, 0.0))
                    }
                    MouseScrollDelta::PixelDelta(p) => {
                        let scale = self.scale() as f64;
                        let (dx, dy) = ((p.x / scale) as f32, (p.y / scale) as f32);
                        self.ui.wheel(x, y, (0.0, 0.0), (dx, dy));
                    }
                }
                self.request_redraw_if_needed();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = self.cursor;
                match state {
                    ElementState::Pressed => self.ui.pointer_down(x, y),
                    ElementState::Released => self.ui.pointer_up(x, y),
                }
                self.request_redraw_if_needed();
            }
            // Escape stands in for Android's back: it closes the edit menu
            // or the top layer that closes on back.
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed
                    && event.logical_key == Key::Named(NamedKey::Escape) =>
            {
                if self.ui.back() {
                    self.request_redraw_if_needed();
                }
            }
            WindowEvent::CursorLeft { .. } => self.ui.pointer_cancel(),
            WindowEvent::RedrawRequested => self.redraw(),
            _ => {}
        }
    }
}

/// Opens a window and runs the app until it is closed. `app` is a function
/// returning the root view, or `app(root).provide(..)`.
///
/// With `MORPHO_PREVIEW=serve` (set by `morpho preview --serve`, which the
/// VS Code extension runs) it serves the app's `#[preview]`s instead.
pub fn run(app: impl IntoRoot) {
    if std::env::var_os("MORPHO_PREVIEW").is_some_and(|v| v == "serve") {
        serve();
        return;
    }
    let renderer = Renderer::new();
    let ui = App::new(app.into_root(), renderer.text());
    let mut host = Host {
        ui,
        renderer,
        window: None,
        surface: None,
        cursor: (0.0, 0.0),
    };
    let event_loop = EventLoop::<Wake>::with_user_event()
        .build()
        .expect("event loop");
    let proxy: EventLoopProxy<Wake> = event_loop.create_proxy();
    morpho_core::runtime::set_wake_hook(move || {
        let _ = proxy.send_event(Wake);
    });
    event_loop.set_control_flow(ControlFlow::Wait); // idle app draws nothing
    event_loop.run_app(&mut host).expect("run");
}

fn appearance(theme: winit::window::Theme) -> morpho_core::theme::Appearance {
    match theme {
        winit::window::Theme::Dark => morpho_core::theme::Appearance::Dark,
        winit::window::Theme::Light => morpho_core::theme::Appearance::Light,
    }
}
