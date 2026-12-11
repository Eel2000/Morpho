//! Images from URLs (docs/app-basics.md §11): `image(Image::url(..))`.
//!
//! Core does not reach the network: an [`ImageLoader`] provided above the
//! image fetches the bytes (`morpho_http::Http::image_loader()` makes one)
//! and keeps the images it fetched in a memory cache, least recently used
//! first out. The bytes are drawn by the backend, which decodes them the
//! first time they are drawn and keeps the decoded pixels in its own cache.

use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use super::any::AnyView;
use super::leaf::DataImage;
use super::{component, try_use_ctx, zstack, TaskExt, Text, ViewExt};
use crate::image::{ImageData, ImageError};
use crate::runtime::state;

/// Encoded bytes kept by default: 32 MiB.
const DEFAULT_CACHE_BYTES: usize = 32 << 20;

/// Any error, as a fetch returns it.
type BoxError = Box<dyn std::error::Error + Send + Sync>;

type Fetch = Rc<dyn Fn(String) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, BoxError>>>>>;

/// Why [`ImageLoader::load`] has no image.
#[derive(Debug)]
pub enum ImageLoadError {
    /// The fetch failed: the loader's own error (no network, an HTTP error
    /// status, ...).
    Fetch(BoxError),
    /// The bytes are not an image Morpho can draw.
    Decode(ImageError),
}

impl std::fmt::Display for ImageLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImageLoadError::Fetch(e) => write!(f, "could not fetch the image: {e}"),
            ImageLoadError::Decode(e) => write!(f, "could not decode the image: {e}"),
        }
    }
}

impl std::error::Error for ImageLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ImageLoadError::Fetch(e) => Some(&**e),
            ImageLoadError::Decode(e) => Some(e),
        }
    }
}

/// Fetches images for `image(Image::url(..))` and keeps them in memory.
/// Provide one above the images, usually on the app:
///
/// ```ignore
/// let http = Http::new();
/// app(root).provide(http.clone()).provide(http.image_loader())
/// ```
///
/// Clones share the cache.
#[derive(Clone)]
pub struct ImageLoader {
    fetch: Fetch,
    cache: Rc<RefCell<ImageCache>>,
}

impl std::fmt::Debug for ImageLoader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageLoader").finish_non_exhaustive()
    }
}

impl ImageLoader {
    /// A loader that gets an image's bytes with `fetch` (on the UI thread's
    /// executor: hand the I/O to another thread and await it). The error
    /// can be any error type, or a message (`String`); the image then
    /// stays empty.
    pub fn new<F, Fut, E>(fetch: F) -> Self
    where
        F: Fn(String) -> Fut + 'static,
        Fut: Future<Output = Result<Vec<u8>, E>> + 'static,
        E: Into<BoxError> + 'static,
    {
        Self {
            fetch: Rc::new(move |url| {
                let bytes = fetch(url);
                Box::pin(async move { bytes.await.map_err(Into::into) })
            }),
            cache: Rc::new(RefCell::new(ImageCache {
                limit: DEFAULT_CACHE_BYTES,
                ..ImageCache::default()
            })),
        }
    }

    /// How many encoded bytes the memory cache keeps.
    pub fn cache_bytes(self, limit: usize) -> Self {
        self.cache.borrow_mut().limit = limit;
        self
    }

    /// The image for `url` if it is in the cache.
    pub fn cached(&self, url: &str) -> Option<ImageData> {
        self.cache.borrow_mut().get(url)
    }

    /// The image for `url`: from the cache, or fetched and then cached.
    pub async fn load(&self, url: &str) -> Result<ImageData, ImageLoadError> {
        if let Some(image) = self.cached(url) {
            return Ok(image);
        }
        let bytes = (self.fetch)(url.to_string())
            .await
            .map_err(ImageLoadError::Fetch)?;
        let image = ImageData::decode(&bytes).map_err(ImageLoadError::Decode)?;
        self.cache.borrow_mut().put(url, image.clone());
        Ok(image)
    }
}

#[derive(Default)]
struct ImageCache {
    images: HashMap<String, (ImageData, u64)>,
    bytes: usize,
    limit: usize,
    clock: u64,
}

impl ImageCache {
    fn get(&mut self, url: &str) -> Option<ImageData> {
        self.clock += 1;
        let clock = self.clock;
        self.images.get_mut(url).map(|(image, used)| {
            *used = clock;
            image.clone()
        })
    }

    fn put(&mut self, url: &str, image: ImageData) {
        self.clock += 1;
        self.bytes += image.bytes().len();
        if let Some((old, _)) = self.images.insert(url.to_string(), (image, self.clock)) {
            self.bytes -= old.bytes().len();
        }
        while self.bytes > self.limit && self.images.len() > 1 {
            let oldest = self
                .images
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .map(|(url, _)| url.clone());
            let Some(oldest) = oldest else { break };
            if let Some((gone, _)) = self.images.remove(&oldest) {
                self.bytes -= gone.bytes().len();
            }
        }
    }
}

/// The image at `url`, once its loader has it.
pub(crate) fn url_image(url: String) -> AnyView {
    component(move || {
        let loader = try_use_ctx::<ImageLoader>();
        // What the last fetch gave, and for which URL.
        let fetched = state(None::<(String, Option<ImageData>)>);
        let shown = fetched
            .get()
            .filter(|(u, _)| *u == url)
            .and_then(|(_, image)| image)
            .or_else(|| loader.as_ref().and_then(|l| l.cached(&url)));
        let view = match shown.clone() {
            Some(data) => DataImage { data }.any(),
            None => zstack(Vec::<Text>::new()).any(),
        };
        let u = url.clone();
        view.task_id(url.clone(), async move {
            if shown.is_some() {
                return;
            }
            let image = match loader {
                Some(loader) => match loader.load(&u).await {
                    Ok(image) => Some(image),
                    Err(error) => {
                        if cfg!(debug_assertions) {
                            eprintln!("image: {u}: {error}");
                        }
                        None
                    }
                },
                None => {
                    if cfg!(debug_assertions) {
                        eprintln!("image: no ImageLoader was provided above the image of {u}");
                    }
                    None
                }
            };
            fetched.set(Some((u, image)));
        })
        .any()
    })
    .any()
}

#[cfg(test)]
#[path = "../app/url_image_tests.rs"]
mod tests;
