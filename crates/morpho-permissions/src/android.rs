//! Android: `MorphoPermissions` in the Kotlin host.

use morpho_android::platform::{self, Arg};

use crate::{android_status, pending, ready, Answer, Pending, Permission, Status};

const CLASS: &str = "dev.morpho.MorphoPermissions";

fn names(permission: Permission) -> Vec<String> {
    permission
        .android_names()
        .iter()
        .map(|s| s.to_string())
        .collect()
}

pub(crate) fn status(permission: Permission) -> Pending<Status> {
    let granted: Vec<bool> = permission
        .android_names()
        .iter()
        .map(|name| {
            platform::call_static_int(
                CLASS,
                "status",
                "(Landroid/content/Context;Ljava/lang/String;)I",
                &[Arg::Context, Arg::Str(name)],
            )
            .map_err(|e| log::warn!("morpho-permissions: {e}"))
                == Ok(0)
        })
        .collect();
    ready(android_status(permission, &granted))
}

pub(crate) fn request(permission: Permission) -> Pending<Status> {
    let (answer, pending): (Answer<Status>, _) = pending();
    let reply = answer.clone();
    let id = platform::on_result(move |_code, statuses| {
        let granted: Vec<bool> = statuses.iter().map(|s| *s == 0).collect();
        reply.send(android_status(permission, &granted));
    });
    let names = names(permission);
    if let Err(e) = platform::call_static_void(
        CLASS,
        "request",
        "(Landroid/content/Context;[Ljava/lang/String;J)V",
        &[Arg::Context, Arg::Strs(&names), Arg::Long(id)],
    ) {
        log::warn!("morpho-permissions: {e}");
        platform::forget(id);
        answer.send(Status::Denied);
    }
    pending
}

pub(crate) fn open_settings() {
    if let Err(e) = platform::call_static_void(
        CLASS,
        "openSettings",
        "(Landroid/content/Context;)V",
        &[Arg::Context],
    ) {
        log::warn!("morpho-permissions: {e}");
    }
}
