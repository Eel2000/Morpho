//! `image(Image::url(..))`: fetched through the provided loader, cached,
//! and empty without one or on a failure.

use std::cell::Cell;
use std::rc::Rc;

use crate::prelude::*;
use crate::text::FixedWidthText;
use crate::view::IntoRoot;
use crate::{DrawCmd, Rect};

/// The header of a `width` × `height` PNG: all core reads.
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    png.extend(b"IHDR");
    png.extend(width.to_be_bytes());
    png.extend(height.to_be_bytes());
    png
}

/// A loader that answers every URL ending in ".png" with a 200 × 100 PNG,
/// and counts its fetches.
fn loader(fetches: Rc<Cell<u32>>) -> ImageLoader {
    ImageLoader::new(move |url: String| {
        fetches.set(fetches.get() + 1);
        async move {
            if url.ends_with(".png") {
                Ok(png(200, 100))
            } else {
                Err(format!("404 {url}"))
            }
        }
    })
}

fn start(root: impl View) -> App {
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    app
}

/// The images drawn, as their boxes.
fn images(app: &mut App) -> Vec<Rect> {
    app.frame()
        .commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Image { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect()
}

/// Frames until the fetch has run and its result shows.
fn settle(app: &mut App) -> Vec<Rect> {
    for _ in 0..3 {
        app.frame();
    }
    images(app)
}

#[test]
fn an_image_shows_once_fetched() {
    let fetches = Rc::new(Cell::new(0));
    let root = app(|| vstack((image(Image::url("https://example.com/a.png")),)))
        .provide(loader(fetches.clone()));
    let mut app = start(root.into_root());
    let shown = settle(&mut app);
    assert_eq!(shown.len(), 1);
    assert_eq!((shown[0].width, shown[0].height), (200.0, 100.0));
    assert_eq!(fetches.get(), 1);
}

#[test]
fn the_cache_serves_the_same_url_again() {
    let fetches = Rc::new(Cell::new(0));
    let more = State::new(false);
    // The root's own body runs once: the part that reads `more` is a
    // component.
    let root = app(move || {
        component(move || {
            vstack((
                image(Image::url("https://example.com/a.png")).size(50.0, 50.0),
                more.get()
                    .then(|| image(Image::url("https://example.com/a.png")).size(50.0, 50.0)),
            ))
        })
    })
    .provide(loader(fetches.clone()));
    let mut app = start(root.into_root());
    assert_eq!(settle(&mut app).len(), 1);
    more.set(true);
    // Drawn in the first frame it is in: no fetch to wait for.
    assert_eq!(images(&mut app).len(), 2);
    assert_eq!(fetches.get(), 1);
}

#[test]
fn without_a_loader_or_on_a_failure_it_stays_empty() {
    let root = || {
        vstack((
            image(Image::url("https://example.com/a.png")).size(40.0, 40.0),
            text("after"),
        ))
    };
    let mut app = start(root.into_root());
    assert!(settle(&mut app).is_empty());
    let fetches = Rc::new(Cell::new(0));
    let root = app_with_missing(fetches.clone());
    let mut app = start(root.into_root());
    assert!(settle(&mut app).is_empty());
    assert_eq!(fetches.get(), 1);
}

fn app_with_missing(fetches: Rc<Cell<u32>>) -> impl IntoRoot {
    app(|| vstack((image(Image::url("https://example.com/missing.jpg")),))).provide(loader(fetches))
}

#[test]
fn the_cache_lets_the_oldest_go_past_its_size() {
    let fetches = Rc::new(Cell::new(0));
    // Room for one 24-byte PNG header, not two.
    let loader = loader(fetches.clone()).cache_bytes(40);
    let shown = State::new(0u32);
    let root = app(move || {
        component(move || {
            let n = shown.get();
            vstack((image(Image::url(format!("https://example.com/{n}.png"))),))
        })
    })
    .provide(loader.clone());
    let mut app = start(root.into_root());
    settle(&mut app);
    shown.set(1);
    settle(&mut app);
    assert!(loader.cached("https://example.com/1.png").is_some());
    assert!(
        loader.cached("https://example.com/0.png").is_none(),
        "the oldest went"
    );
    assert_eq!(fetches.get(), 2);
}

/// Runs a future that never waits.
fn now<T>(future: impl std::future::Future<Output = T>) -> T {
    use std::future::Future as _;
    use std::task::{Context, Poll, Waker};
    let mut future = std::pin::pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut cx) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the future waited"),
    }
}

#[test]
fn a_failure_says_whether_the_fetch_or_the_decoding_failed() {
    use std::error::Error as _;

    let loader = loader(Rc::new(Cell::new(0)));
    match now(loader.load("https://example.com/missing.jpg")) {
        Err(crate::view::ImageLoadError::Fetch(e)) => {
            assert_eq!(e.to_string(), "404 https://example.com/missing.jpg")
        }
        other => panic!("{other:?}"),
    }

    let garbage = ImageLoader::new(|_url: String| async { Ok::<_, String>(b"text".to_vec()) });
    let error = now(garbage.load("https://example.com/a.png")).unwrap_err();
    assert!(
        matches!(
            error,
            crate::view::ImageLoadError::Decode(crate::image::ImageError::Unsupported)
        ),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "could not decode the image: neither a PNG nor a JPEG image"
    );
    assert!(error.source().is_some());
}
