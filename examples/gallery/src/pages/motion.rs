use morpho_core::prelude::*;

use crate::components::{block, heading, primary_button, screen, tonal_button};
use crate::routes::Page;
use crate::theme::MUTED;

/// Animations: values that follow a state with `animate`, a controller
/// nudged with a speed, and a view that comes and goes with a transition.
#[component]
pub fn motion() -> impl View {
    let big = state(false);
    let turned = state(false);
    let shown = state(true);
    let c = colors();

    // A springy size and a colour that follow `big`, an angle for `turned`.
    let size = animate(
        if big.get() { 140.0 } else { 64.0 },
        Animation::spring().damping(0.55),
    );
    let tint = animate(
        if big.get() { c.tertiary } else { c.primary },
        Animation::tween(0.3),
    );
    let angle = animate(
        if turned.get() { 180.0 } else { 0.0 },
        Animation::tween(0.6).curve(Curve::EMPHASIZED_DECELERATE),
    );

    // Pushed sideways with a speed, it springs back to 0 and wobbles.
    let x = animation_controller(0.0f32);
    let nudge = x.clone();

    screen(
        Page::Motion,
        vstack((
            heading("animate"),
            block(tint)
                .size(size, size)
                .corner_radius(size / 4.0)
                .rotation(angle),
            hstack((
                primary_button("Grow", move || big.update(|b| *b = !*b)),
                tonal_button("Turn", move || turned.update(|t| *t = !*t)),
            ))
            .spacing(8.0),
            heading("animation_controller"),
            block(c.secondary)
                .size(48.0, 48.0)
                .corner_radius(24.0)
                .offset(x.value(), 0.0),
            tonal_button("Nudge", move || {
                nudge.animate_to_with_velocity(0.0, Animation::spring().damping(0.3), 1800.0)
            }),
            heading(".transition"),
            tonal_button(if shown.get() { "Hide" } else { "Show" }, move || {
                shown.update(|s| *s = !*s)
            }),
            shown.get().then(|| {
                text("I fade and slide in from the bottom")
                    .padding(12.0)
                    .background(c.secondary_container)
                    .corner_radius(12.0)
                    .transition(Transition::fade().and(Transition::slide(Edge::Bottom)))
            }),
            text(if reduce_motion() {
                "Reduce motion is on: values jump, transitions fade"
            } else {
                "Turn on Remove animations / Reduce Motion to see them jump"
            })
            .font_size(13.0)
            .color(MUTED),
        ))
        .spacing(12.0),
    )
}
