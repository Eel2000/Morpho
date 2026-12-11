//! Android: `MorphoNotifications` in the Kotlin host.

use morpho_android::platform::{self, Arg};

use crate::Notification;

const CLASS: &str = "dev.morpho.MorphoNotifications";

pub(crate) fn schedule(n: &Notification) {
    let delay = i64::try_from(n.delay.as_millis()).unwrap_or(i64::MAX);
    if let Err(e) = platform::call_static_void(
        CLASS,
        "show",
        "(Landroid/content/Context;ILjava/lang/String;Ljava/lang/String;J)V",
        &[
            Arg::Context,
            Arg::Int(n.id),
            Arg::Str(&n.title),
            Arg::Str(&n.body),
            Arg::Long(delay),
        ],
    ) {
        log::warn!("morpho-notifications: {e}");
    }
}

pub(crate) fn cancel(id: i32) {
    if let Err(e) = platform::call_static_void(
        CLASS,
        "cancel",
        "(Landroid/content/Context;I)V",
        &[Arg::Context, Arg::Int(id)],
    ) {
        log::warn!("morpho-notifications: {e}");
    }
}
