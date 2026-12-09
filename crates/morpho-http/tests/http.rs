//! `Http` against a small HTTP/1.1 server on localhost: plain `http`, so
//! no TLS and no network.

use std::future::Future;
use std::io::{BufRead, BufReader, Read, Write};
use std::marker::PhantomData;
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::Thread;
use std::time::{Duration, Instant};

use morpho_core::prelude::*;
use morpho_core::text::FixedWidthText;
use morpho_core::DrawCmd;
use morpho_http::{Error, Http, StatusCode};
use serde::{Deserialize, Serialize};

/// Starts the server on a free port and returns its base URL.
fn server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || answer(stream));
        }
    });
    base
}

fn answer(mut stream: TcpStream) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    let mut length = 0;
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim_end().to_string();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = v.trim().parse().unwrap();
        }
        headers.push(line);
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let path = first.split(' ').nth(1).unwrap_or("/").to_string();
    let header = |name: &str| {
        headers
            .iter()
            .find_map(|h| {
                let (key, value) = h.split_once(':')?;
                key.eq_ignore_ascii_case(name)
                    .then(|| value.trim().to_string())
            })
            .unwrap_or_default()
    };
    let (status, kind, out): (&str, &str, Vec<u8>) = match path.split('?').next().unwrap() {
        "/hello" => ("200 OK", "text/plain", b"hello".to_vec()),
        "/todo" => (
            "200 OK",
            "application/json",
            br#"{"id":1,"title":"Buy milk","done":false}"#.to_vec(),
        ),
        "/echo" => ("200 OK", "application/json", body),
        "/query" => (
            "200 OK",
            "text/plain",
            path.split('?').nth(1).unwrap_or("").as_bytes().to_vec(),
        ),
        "/agent" => ("200 OK", "text/plain", header("user-agent").into_bytes()),
        "/auth" => ("200 OK", "text/plain", header("authorization").into_bytes()),
        "/broken" => ("200 OK", "application/json", b"{not json".to_vec()),
        _ => ("404 Not Found", "text/plain", b"nothing here".to_vec()),
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        out.len()
    );
    let _ = stream.write_all(&out);
}

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park_timeout(Duration::from_millis(50));
    }
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct Todo {
    id: u32,
    title: String,
    done: bool,
}

#[test]
fn get_reads_text() {
    let base = server();
    let http = Http::new();
    let text = block_on(async { http.get(format!("{base}/hello")).send().await?.text().await });
    assert_eq!(text.unwrap(), "hello");
}

#[test]
fn json_decodes_into_a_type() {
    let base = server();
    let http = Http::new();
    let todo: Todo =
        block_on(async { http.get(format!("{base}/todo")).send().await?.json().await }).unwrap();
    assert_eq!(
        todo,
        Todo {
            id: 1,
            title: "Buy milk".into(),
            done: false
        }
    );
}

#[test]
fn post_sends_a_json_body() {
    let base = server();
    let http = Http::new();
    let sent = Todo {
        id: 2,
        title: "Call home".into(),
        done: true,
    };
    let back: Todo = block_on(async {
        http.post(format!("{base}/echo"))
            .json(&sent)
            .send()
            .await?
            .json()
            .await
    })
    .unwrap();
    assert_eq!(back, sent);
}

#[test]
fn query_headers_and_the_user_agent_go_out() {
    let base = server();
    let http = Http::new();
    let (query, agent, auth) = block_on(async {
        let q = http
            .get(format!("{base}/query"))
            .query(&[("q", "a b"), ("page", "2")])
            .send()
            .await?
            .text()
            .await?;
        let a = http
            .get(format!("{base}/agent"))
            .send()
            .await?
            .text()
            .await?;
        let t = http
            .get(format!("{base}/auth"))
            .bearer_auth("secret")
            .send()
            .await?
            .text()
            .await?;
        Ok::<_, Error>((q, a, t))
    })
    .unwrap();
    assert_eq!(query, "q=a+b&page=2");
    assert_eq!(agent, morpho_http::USER_AGENT);
    assert_eq!(auth, "Bearer secret");
}

#[test]
fn an_error_status_becomes_an_error_only_when_asked() {
    let base = server();
    let http = Http::new();
    let response = block_on(http.get(format!("{base}/missing")).send()).unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    match response.error_for_status() {
        Err(Error::Status(StatusCode::NOT_FOUND, url)) => assert!(url.path().ends_with("/missing")),
        other => panic!("expected a 404 error, got {:?}", other.map(|r| r.status())),
    }
}

#[test]
fn a_body_that_is_not_json_is_a_json_error() {
    let base = server();
    let http = Http::new();
    let result: Result<Todo, Error> = block_on(async {
        http.get(format!("{base}/broken"))
            .send()
            .await?
            .json()
            .await
    });
    assert!(matches!(result, Err(Error::Json(_))), "{result:?}");
}

#[test]
fn a_refused_connection_says_why() {
    // A port that was free a moment ago: nothing listens there.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let http = Http::new();
    let error = block_on(http.get(format!("http://127.0.0.1:{port}/")).send())
        .err()
        .expect("nothing listens there");
    assert!(matches!(error, Error::Request(_)));
    let message = error.to_string();
    assert!(
        message.contains(": "),
        "the cause is part of the message: {message}"
    );
}

/// A type the UI reads: `Rc` keeps it off other threads.
#[derive(Deserialize)]
struct UiTodo {
    title: String,
    #[serde(skip)]
    _ui_only: PhantomData<Rc<()>>,
}

#[test]
fn a_task_awaits_a_request_and_decodes_a_type_that_is_not_send() {
    let base = server();
    let http = Http::new();
    let root = component(move || {
        let title = state(String::from("loading"));
        let (http, url) = (http.clone(), format!("{base}/todo"));
        text(title.get()).task(async move {
            let todo: UiTodo = http.get(url).send().await.unwrap().json().await.unwrap();
            title.set(todo.title);
        })
    });
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    let start = Instant::now();
    loop {
        let shown: Vec<String> = app
            .frame()
            .commands()
            .iter()
            .filter_map(|c| match c {
                DrawCmd::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        if shown == ["Buy milk"] {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "still {shown:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

// Over the internet, so not run by default: `cargo test -p morpho-http --
// --ignored`. They check that the platform verifier accepts a real
// certificate and rejects bad ones.

#[test]
#[ignore = "needs the internet"]
fn https_with_a_valid_certificate_works() {
    let http = Http::new();
    let response = block_on(
        http.get("https://api.github.com/repos/rust-lang/rust")
            .send(),
    )
    .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[test]
#[ignore = "needs the internet"]
fn https_with_a_bad_certificate_fails() {
    let http = Http::new();
    for url in [
        "https://expired.badssl.com/",
        "https://self-signed.badssl.com/",
    ] {
        match block_on(http.get(url).send()) {
            Err(Error::Request(e)) => eprintln!("{url}: {}", Error::Request(e)),
            Ok(r) => panic!("{url} was accepted ({})", r.status()),
            Err(e) => panic!("{url}: unexpected {e}"),
        }
    }
}
