use std::time::Instant;

use morpho_core::prelude::*;
use morpho_http::Http;
use serde::Deserialize;

use crate::components::{heading, primary_button, screen, tonal_button};
use crate::routes::Page;
use crate::theme::{self, accent, danger, muted};

/// The part of GitHub's repository JSON this screen shows.
#[derive(Deserialize)]
struct Repo {
    full_name: String,
    description: Option<String>,
    stargazers_count: u64,
    forks_count: u64,
    language: Option<String>,
}

/// What the last request gave.
#[derive(Clone, PartialEq)]
enum Shown {
    Idle,
    Loading(String),
    Repo {
        title: String,
        about: String,
        numbers: String,
    },
    Text(String),
    Failed(String),
}

/// HTTP: a repository from GitHub's API decoded from JSON, and two
/// certificates the platform verifier must reject.
#[component]
pub fn http() -> impl View {
    let api = use_ctx::<Http>();
    let repo = state(String::from("rust-lang/rust"));
    // Each tap bumps `request` with the URL to load; `.task_id` runs it.
    let request = state((0u32, String::new()));
    let shown = state(Shown::Idle);

    let load = move |url: String| request.update(|(n, u)| (*n, *u) = (*n + 1, url));
    let fetch_repo = move || {
        load(format!(
            "https://api.github.com/repos/{}",
            repo.get().trim()
        ))
    };
    let expired = move || load("https://expired.badssl.com/".into());
    let self_signed = move || load("https://self-signed.badssl.com/".into());

    let result = card(shown.get()).task_id(request.get(), async move {
        let (n, url) = request.get();
        if n == 0 {
            return;
        }
        shown.set(Shown::Loading(url.clone()));
        let started = Instant::now();
        let response = match api
            .get(&url)
            .send()
            .await
            .and_then(|r| r.error_for_status())
        {
            Ok(response) => response,
            Err(e) => return shown.set(Shown::Failed(e.to_string())),
        };
        let took = started.elapsed().as_millis();
        if url.starts_with("https://api.github.com/") {
            match response.json::<Repo>().await {
                Ok(r) => shown.set(Shown::Repo {
                    title: r.full_name,
                    about: r.description.unwrap_or_default(),
                    numbers: format!(
                        "★ {}  ·  {} forks  ·  {}  ·  {took} ms",
                        r.stargazers_count,
                        r.forks_count,
                        r.language.unwrap_or_else(|| "no language".into())
                    ),
                }),
                Err(e) => shown.set(Shown::Failed(e.to_string())),
            }
        } else {
            let status = response.status();
            shown.set(Shown::Text(format!(
                "{status} in {took} ms: the certificate was accepted"
            )));
        }
    });

    screen(
        Page::Http,
        vstack((
            vstack((
                heading("JSON from an API"),
                note("GET api.github.com/repos/<owner/name>, sent from the I/O thread and decoded into a struct here."),
                text_field(repo)
                    .placeholder("owner/name")
                    .submit_label(Submit::Go)
                    .on_submit(fetch_repo)
                    .fill_max_width(),
                primary_button("Fetch", fetch_repo).fill_max_width(),
            ))
            .spacing(8.0),
            vstack((
                heading("Certificates the phone must reject"),
                note("The platform verifier checks HTTPS against the phone's own trust store. Both of these must fail."),
                hstack((
                    tonal_button("Expired", expired).weight(1.0),
                    tonal_button("Self-signed", self_signed).weight(1.0),
                ))
                .spacing(8.0),
            ))
            .spacing(8.0),
            // Last, so the buttons above stay put as the result changes.
            result,
        ))
        .spacing(20.0),
    )
}

fn note(label: &str) -> impl View {
    text(label).font_size(14.0).color(muted())
}

/// The last result, in a card.
fn card(shown: Shown) -> impl View {
    let lines: Vec<(String, f32, Color)> = match shown {
        Shown::Idle => vec![("Nothing fetched yet".into(), 14.0, muted())],
        Shown::Loading(url) => vec![("Loading…".into(), 15.0, accent()), (url, 12.0, muted())],
        Shown::Repo {
            title,
            about,
            numbers,
        } => vec![
            (title, 17.0, accent()),
            (about, 14.0, muted()),
            (numbers, 13.0, muted()),
        ],
        Shown::Text(t) => vec![(t, 14.0, accent())],
        Shown::Failed(e) => vec![("Failed".into(), 15.0, danger()), (e, 12.0, muted())],
    };
    vstack(
        lines
            .into_iter()
            .filter(|(t, _, _)| !t.is_empty())
            .map(|(t, size, color)| text(t).font_size(size).color(color))
            .collect::<Vec<_>>(),
    )
    .spacing(4.0)
    .padding(12.0)
    .fill_max_width()
    .background(theme::card())
    .corner_radius(12.0)
}
