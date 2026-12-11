//! Morpho's HTTP client (docs/app-basics.md §9.2): `reqwest` on the I/O
//! thread of `morpho-io`, awaited on the UI thread.
//!
//! ```ignore
//! let api = use_ctx::<Http>();
//! spawn(async move {
//!     let repo: Repo = api.get("https://api.github.com/repos/rust-lang/rust")
//!         .send().await?
//!         .error_for_status()?
//!         .json().await?;
//!     name.set(repo.full_name);
//! });
//! ```
//!
//! Requests and bodies cross to the I/O thread; JSON is decoded back on the
//! UI thread, so the types an app reads need not be `Send`.
//!
//! **TLS** goes through rustls with ring. Certificates are checked by the
//! platform (`rustls-platform-verifier`): Android's trust manager, Apple's
//! Security framework, Windows' CryptoAPI, so user-installed and enterprise
//! CAs work. On Android that needs a small Kotlin component, which
//! `cargo xtask android` adds to the APK. The `webpki-roots` feature uses
//! Mozilla's roots bundled in the app instead.

use std::fmt;
use std::sync::Once;
use std::time::Duration;

use bytes::Bytes;
use morpho_io::background;
use serde::de::DeserializeOwned;
use serde::Serialize;

pub use reqwest::header::{self, HeaderMap, HeaderName, HeaderValue};
pub use reqwest::{Method, StatusCode, Url};

/// What a request sends as its `User-Agent` unless it sets one.
pub const USER_AGENT: &str = concat!("morpho-http/", env!("CARGO_PKG_VERSION"));

/// A request that failed: it could not be sent, the server answered with an
/// error status ([`Response::error_for_status`]), or the body was not the
/// expected JSON.
#[derive(Debug)]
pub enum Error {
    /// The request could not be sent or its answer could not be read.
    Request(reqwest::Error),
    /// The server answered with an error status for this URL.
    Status(StatusCode, Url),
    /// The body was not the expected JSON.
    Json(serde_json::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Request(e) => {
                write!(f, "{e}")?;
                // reqwest's message is short ("error sending request"); the
                // cause says what went wrong (DNS, TLS, refused).
                let mut source = std::error::Error::source(e);
                while let Some(cause) = source {
                    write!(f, ": {cause}")?;
                    source = cause.source();
                }
                Ok(())
            }
            Error::Status(status, url) => write!(f, "{status} from {url}"),
            Error::Json(e) => write!(f, "the response is not the expected JSON: {e}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Request(e) => Some(e),
            Error::Status(..) => None,
            Error::Json(e) => Some(e),
        }
    }
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Error::Request(e)
    }
}

/// A `Result` whose error is this crate's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// An HTTP client: a cheap handle (connections are pooled inside), made
/// once and provided to the app with `app(root).provide(Http::new())`.
#[derive(Clone, Debug)]
pub struct Http {
    client: reqwest::Client,
}

impl Http {
    /// A client with a 30 s timeout per request and gzip responses
    /// decoded.
    ///
    /// # Panics
    /// If TLS cannot be set up (on Android: before the host has started).
    pub fn new() -> Self {
        Self::builder()
            .build()
            .unwrap_or_else(|e| panic!("morpho-http: cannot make the client: {e}"))
    }

    /// Starts a client with other settings: `Http::builder().timeout(..)`.
    pub fn builder() -> HttpBuilder {
        setup_tls();
        HttpBuilder {
            inner: reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .timeout(Duration::from_secs(30)),
        }
    }

    /// A GET request to `url`.
    pub fn get(&self, url: impl AsRef<str>) -> Request {
        self.request(Method::GET, url)
    }

    /// A POST request to `url`.
    pub fn post(&self, url: impl AsRef<str>) -> Request {
        self.request(Method::POST, url)
    }

    /// A PUT request to `url`.
    pub fn put(&self, url: impl AsRef<str>) -> Request {
        self.request(Method::PUT, url)
    }

    /// A PATCH request to `url`.
    pub fn patch(&self, url: impl AsRef<str>) -> Request {
        self.request(Method::PATCH, url)
    }

    /// A DELETE request to `url`.
    pub fn delete(&self, url: impl AsRef<str>) -> Request {
        self.request(Method::DELETE, url)
    }

    /// A loader for `image(Image::url(..))` that fetches with this client;
    /// provide it above the images:
    ///
    /// ```ignore
    /// let http = Http::new();
    /// app(root).provide(http.clone()).provide(http.image_loader())
    /// ```
    ///
    /// An error status or a failed request leaves the image empty.
    pub fn image_loader(&self) -> morpho_core::view::ImageLoader {
        let http = self.clone();
        morpho_core::view::ImageLoader::new(move |url: String| {
            let request = http.get(&url);
            async move {
                let response = request
                    .send()
                    .await
                    .and_then(Response::error_for_status)
                    .map_err(|e| e.to_string())?;
                let bytes = response.bytes().await.map_err(|e| e.to_string())?;
                Ok(bytes.to_vec())
            }
        })
    }

    /// A request with any method to `url`.
    pub fn request(&self, method: Method, url: impl AsRef<str>) -> Request {
        Request {
            inner: self.client.request(method, url.as_ref()),
            body_error: None,
        }
    }
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

/// Settings for an [`Http`] client.
#[derive(Debug)]
pub struct HttpBuilder {
    inner: reqwest::ClientBuilder,
}

impl HttpBuilder {
    /// The longest a request may take, from sending to the last byte.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.inner = self.inner.timeout(timeout);
        self
    }

    /// The longest the connection may take to open.
    pub fn connect_timeout(mut self, timeout: Duration) -> Self {
        self.inner = self.inner.connect_timeout(timeout);
        self
    }

    /// Headers sent with every request.
    pub fn default_headers(mut self, headers: HeaderMap) -> Self {
        self.inner = self.inner.default_headers(headers);
        self
    }

    /// The `User-Agent` header sent with every request.
    pub fn user_agent(mut self, agent: impl AsRef<str>) -> Self {
        self.inner = self.inner.user_agent(agent.as_ref());
        self
    }

    /// The client, or an error if the TLS backend cannot start.
    pub fn build(self) -> Result<Http> {
        #[cfg(feature = "webpki-roots")]
        let inner = self.inner.tls_certs_only(
            webpki_root_certs::TLS_SERVER_ROOT_CERTS
                .iter()
                .map(|cert| reqwest::Certificate::from_der(cert.as_ref()))
                .collect::<std::result::Result<Vec<_>, _>>()?,
        );
        #[cfg(not(feature = "webpki-roots"))]
        let inner = self.inner;
        // reqwest looks up Tokio's runtime while building (for its
        // timers); an app builds its client on the UI thread, which has none.
        Ok(Http {
            client: morpho_io::with_runtime(|| inner.build())?,
        })
    }
}

/// A request being built. Nothing is sent until [`Request::send`].
#[must_use = "a request does nothing until it is sent"]
#[derive(Debug)]
pub struct Request {
    inner: reqwest::RequestBuilder,
    /// A body that failed to serialise, reported by `send`.
    body_error: Option<serde_json::Error>,
}

impl Request {
    /// Adds a header to every request.
    pub fn header(mut self, name: impl AsRef<str>, value: impl AsRef<str>) -> Self {
        self.inner = self.inner.header(name.as_ref(), value.as_ref());
        self
    }

    /// Adds these headers to every request.
    pub fn headers(mut self, headers: HeaderMap) -> Self {
        self.inner = self.inner.headers(headers);
        self
    }

    /// `Authorization: Bearer <token>`.
    pub fn bearer_auth(mut self, token: impl fmt::Display) -> Self {
        self.inner = self.inner.bearer_auth(token);
        self
    }

    /// Adds `pairs` to the URL's query string, encoded:
    /// `.query(&[("q", "morpho"), ("page", "2")])`.
    pub fn query<T: Serialize + ?Sized>(mut self, pairs: &T) -> Self {
        self.inner = self.inner.query(pairs);
        self
    }

    /// The body, as JSON (`Content-Type: application/json`). Serialised
    /// here, on the calling thread, so `body` need not be `Send`.
    pub fn json<T: Serialize + ?Sized>(mut self, body: &T) -> Self {
        match serde_json::to_vec(body) {
            Ok(bytes) => {
                self.inner = self
                    .inner
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(bytes);
            }
            Err(e) => self.body_error = Some(e),
        }
        self
    }

    /// The body, as is.
    pub fn body(mut self, body: impl Into<Bytes>) -> Self {
        self.inner = self.inner.body(body.into());
        self
    }

    /// This request's own timeout, instead of the client's.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.inner = self.inner.timeout(timeout);
        self
    }

    /// Sends the request from the I/O thread. Resolves once the status and
    /// headers have arrived; read the body with [`Response::text`],
    /// [`Response::json`] or [`Response::bytes`]. Dropping the future
    /// cancels the request.
    pub async fn send(self) -> Result<Response> {
        if let Some(e) = self.body_error {
            return Err(Error::Json(e));
        }
        // Called inside the future: reqwest starts its timeout timer when
        // `send` is called, which needs the I/O thread's runtime.
        let request = self.inner;
        let inner = background(async move { request.send().await }).await?;
        Ok(Response { inner })
    }
}

/// The answer to a request: its status and headers, and the body still to
/// read.
#[derive(Debug)]
pub struct Response {
    inner: reqwest::Response,
}

impl Response {
    /// The answer's status.
    pub fn status(&self) -> StatusCode {
        self.inner.status()
    }

    /// The answer's headers.
    pub fn headers(&self) -> &HeaderMap {
        self.inner.headers()
    }

    /// The final URL, after redirects.
    pub fn url(&self) -> &Url {
        self.inner.url()
    }

    /// This response, or [`Error::Status`] when the status is 4xx or 5xx.
    pub fn error_for_status(self) -> Result<Self> {
        let status = self.status();
        if status.is_client_error() || status.is_server_error() {
            return Err(Error::Status(status, self.inner.url().clone()));
        }
        Ok(self)
    }

    /// The whole body, read on the I/O thread.
    pub async fn bytes(self) -> Result<Bytes> {
        let inner = self.inner;
        Ok(background(async move { inner.bytes().await }).await?)
    }

    /// The body as text, decoded with the charset the response names
    /// (UTF-8 by default).
    pub async fn text(self) -> Result<String> {
        let inner = self.inner;
        Ok(background(async move { inner.text().await }).await?)
    }

    /// The body read on the I/O thread, then decoded from JSON here.
    pub async fn json<T: DeserializeOwned>(self) -> Result<T> {
        let bytes = self.bytes().await?;
        serde_json::from_slice(&bytes).map_err(Error::Json)
    }
}

/// rustls needs a crypto provider (ring) installed once, and on Android the
/// platform verifier needs the JVM and the app's `Context`.
fn setup_tls() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // ring, not aws-lc-rs: aws-lc-rs needs cmake to cross-compile for
        // Android. rustls marks ring's provider deprecated for lacking
        // post-quantum key exchange; classic X25519 and P-256 remain.
        // Installing fails only if the app installed a provider already:
        // that one is kept.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        #[cfg(target_os = "android")]
        android::init_verifier();
    });
}

#[cfg(target_os = "android")]
mod android {
    use jni::objects::JObject;

    /// Hands the platform verifier the JVM and the `Context` that
    /// `morpho-android` registered with `ndk-context` at startup.
    pub(super) fn init_verifier() {
        let ctx = ndk_context::android_context();
        if ctx.vm().is_null() || ctx.context().is_null() {
            eprintln!("morpho-http: no Android context yet; HTTPS will fail");
            return;
        }
        // SAFETY: ndk-context holds the process's JavaVM.
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) };
        let result = vm.attach_current_thread(|env| -> Result<(), jni::errors::Error> {
            // SAFETY: a global reference to the Context, alive for the
            // whole process; the verifier makes its own global from it.
            let context = unsafe { JObject::from_raw(env, ctx.context().cast()) };
            rustls_platform_verifier::android::init_with_env(env, context)
        });
        if let Err(e) = result {
            eprintln!(
                "morpho-http: the platform verifier could not start ({e}); HTTPS will fail. \
                 Is org.rustls.platformverifier in the APK?"
            );
        }
    }
}
