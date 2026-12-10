//! `App::tick`: the app's work without drawing, while there is no window.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::{DisplayList, DrawCmd, Rect};

fn app(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app
}

fn texts(list: &DisplayList) -> Vec<(String, Rect)> {
    list.commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, rect, .. } => Some((text.clone(), *rect)),
            _ => None,
        })
        .collect()
}

fn labels(app: &mut App) -> Vec<String> {
    texts(&app.frame()).into_iter().map(|(t, _)| t).collect()
}

/// A future the test resolves by hand.
#[derive(Clone, Default)]
struct Signal(Rc<RefCell<(bool, Option<Waker>)>>);

impl Signal {
    fn fire(&self) {
        let mut s = self.0.borrow_mut();
        s.0 = true;
        if let Some(w) = s.1.take() {
            w.wake();
        }
    }
}

impl Future for Signal {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut s = self.0.borrow_mut();
        if s.0 {
            Poll::Ready(())
        } else {
            s.1 = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

#[test]
fn tick_runs_woken_tasks_without_drawing() {
    let signal = Signal::default();
    let s = signal.clone();
    let mut app = app(component(move || {
        let done = state(false);
        let s = s.clone();
        text(if done.get() { "saved" } else { "saving" }).task(async move {
            s.await;
            done.set(true);
        })
    }));
    assert_eq!(labels(&mut app), ["saving"]);
    signal.fire(); // the save finishes while there is no window
    app.tick();
    assert!(app.needs_frame(), "the next frame shows it");
    assert_eq!(labels(&mut app), ["saved"]);
}
