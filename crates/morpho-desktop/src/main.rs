//! Desktop preview host: opens a window and shows the M0 coloured rectangle.

use std::{num::NonZeroU32, rc::Rc};

use morpho_core::{Color, DisplayList, DrawCmd, FrameScheduler, Rect};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

fn build_scene(w: f32, h: f32) -> DisplayList {
    let mut list = DisplayList::new();
    list.push(DrawCmd::Clear(Color::WHITE))
        .push(DrawCmd::FillRoundRect {
            rect: Rect::new(w * 0.2, h * 0.3, w * 0.6, h * 0.4),
            radius: 24.0,
            color: Color::ORANGE,
        });
    list
}

#[derive(Default)]
struct App {
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    scheduler: FrameScheduler,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let window = Rc::new(
            event_loop
                .create_window(Window::default_attributes().with_title("Morpho"))
                .expect("create window"),
        );
        let context = softbuffer::Context::new(window.clone()).expect("context");
        self.surface = Some(softbuffer::Surface::new(&context, window.clone()).expect("surface"));
        self.window = Some(window);
        self.scheduler.request_frame();
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(_) => {
                self.scheduler.request_frame();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                if !self.scheduler.begin_frame() {
                    return;
                }
                let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
                    return;
                };
                let size = window.inner_size();
                let (Some(w), Some(h)) =
                    (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                else {
                    return;
                };
                surface.resize(w, h).expect("resize");
                let scene = build_scene(size.width as f32, size.height as f32);
                if let Some(bgra) =
                    morpho_skia::render_bgra(&scene, size.width as i32, size.height as i32)
                {
                    let mut buffer = surface.buffer_mut().expect("buffer");
                    let (pixels, _) = bgra.as_chunks::<4>();
                    for (dst, px) in buffer.iter_mut().zip(pixels) {
                        *dst = u32::from_le_bytes([px[0], px[1], px[2], 0]);
                    }
                    buffer.present().expect("present");
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait); // idle app draws nothing
    event_loop.run_app(&mut App::default()).expect("run");
}
