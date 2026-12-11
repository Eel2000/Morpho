use std::time::Duration;

use morpho_core::prelude::*;
use morpho_notifications::Notification;
use morpho_permissions::{Permission, Status};

use crate::components::{heading, primary_button, screen, tonal_button};
use crate::routes::Page;
use crate::theme::{accent, muted};

/// Permissions asked the platform's way, and local notifications: now,
/// later, cancelled. The gallery declares its permissions in its
/// Cargo.toml (`[package.metadata.morpho.permissions]`).
#[component]
pub fn device() -> impl View {
    let statuses = state(Vec::<(Permission, Status)>::new());
    let message = state(String::from("No notification yet"));

    // Read every status when the screen opens.
    let list = vstack(
        Permission::ALL
            .iter()
            .map(|&p| permission_row(p, statuses))
            .collect::<Vec<_>>(),
    )
    .spacing(8.0)
    .task(async move {
        let mut all = Vec::new();
        for p in Permission::ALL {
            all.push((p, p.status().await));
        }
        statuses.set(all);
    });

    let notify = move |delay: u64| {
        move || {
            spawn(async move {
                if !morpho_notifications::request_permission().await.allowed() {
                    message.set("Notifications are not allowed".into());
                    return;
                }
                Notification::new(1, "Morpho gallery", format!("Scheduled {delay} s ago"))
                    .after(Duration::from_secs(delay))
                    .schedule();
                message.set(if delay == 0 {
                    "Shown now".into()
                } else {
                    format!("Shows in {delay} s, even with the app closed")
                });
            });
        }
    };

    screen(
        Page::Device,
        vstack((
            vstack((
                heading("Permissions"),
                note("Permission::request() shows the system's dialog the first time; after that it gives the answer the user chose."),
                list,
                tonal_button("Open the app's settings", morpho_permissions::open_settings)
                    .fill_max_width(),
            ))
            .spacing(8.0),
            vstack((
                heading("Notifications"),
                note("Notification::new(..).after(..).schedule(): the system keeps it, and tapping it opens the app."),
                hstack((
                    primary_button("Now", notify(0)).weight(1.0),
                    primary_button("In 10 s", notify(10)).weight(1.0),
                    tonal_button("Cancel", move || {
                        morpho_notifications::cancel(1);
                        message.set("Cancelled".into());
                    })
                    .weight(1.0),
                ))
                .spacing(8.0),
                text(message.get()).font_size(14.0).color(accent()),
            ))
            .spacing(8.0),
        ))
        .spacing(20.0),
    )
}

/// A permission, where it stands, and a button that asks for it.
fn permission_row(permission: Permission, statuses: State<Vec<(Permission, Status)>>) -> impl View {
    let status = statuses
        .get()
        .iter()
        .find(|(p, _)| *p == permission)
        .map(|(_, s)| format!("{s:?}"))
        .unwrap_or_else(|| "…".into());
    hstack((
        vstack((
            text(format!("{permission:?}")).font_size(16.0),
            text(status).font_size(14.0).color(muted()),
        ))
        .spacing(2.0)
        .weight(1.0),
        tonal_button("Ask", move || {
            spawn(async move {
                let status = permission.request().await;
                statuses.update(|all| {
                    all.retain(|(p, _)| *p != permission);
                    all.push((permission, status));
                });
            });
        }),
    ))
    .spacing(12.0)
}

fn note(label: &str) -> impl View {
    text(label).font_size(14.0).color(muted())
}
