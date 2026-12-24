//! iOS: columns of values to scroll and tap, side by side. They stand in for
//! `UIDatePicker`'s wheels (docs/polish.md §10, decision 6).

use std::rc::Rc;

use morpho_core::prelude::*;
use morpho_core::view::AnyView;

use crate::parts::faded;

const ROW: f32 = 40.0;
/// Five rows and half of the ones around them, which say there are more.
pub(crate) const HEIGHT: f32 = ROW * 6.0;

/// Columns next to each other, across the width.
pub(crate) fn columns(columns: impl IntoIterator<Item = AnyView>) -> impl View {
    hstack(columns.into_iter().collect::<Vec<_>>())
        .spacing(4.0)
        .fill_max_width()
        .height(HEIGHT)
}

/// `items` in a scroll, `weight` its share of the width. It opens with the
/// chosen one in the middle; a tap chooses another.
pub(crate) fn column(
    items: Vec<String>,
    chosen: Option<usize>,
    weight: f32,
    pick: impl Fn(usize) + 'static,
) -> AnyView {
    column_where(items, chosen, weight, |_| true, pick)
}

/// A [`column`] where only the items `allowed` says can be chosen: the
/// others are grey and dead.
pub(crate) fn column_where(
    items: Vec<String>,
    chosen: Option<usize>,
    weight: f32,
    allowed: impl Fn(usize) -> bool + 'static,
    pick: impl Fn(usize) + 'static,
) -> AnyView {
    let pick: Rc<dyn Fn(usize)> = Rc::new(pick);
    component(move || {
        let c = colors();
        let content = items.len() as f32 * ROW;
        let middle = chosen.unwrap_or(0) as f32 * ROW - (HEIGHT - ROW) / 2.0;
        // Kept while the column rebuilds: a tap does not move the list.
        let offset = state(middle.clamp(0.0, (content - HEIGHT).max(0.0)));
        let rows: Vec<AnyView> = items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let on = chosen == Some(index);
                let live = allowed(index);
                let label = text(item.clone()).font_size(20.0).color(if on {
                    c.primary
                } else if live {
                    c.on_surface
                } else {
                    faded(c.on_surface, Look::Cupertino)
                });
                let label = if on {
                    label.font_weight(FontWeight::SEMIBOLD)
                } else {
                    label
                };
                let pick = pick.clone();
                let row = zstack(label)
                    .alignment(Alignment::CENTER)
                    .fill_max_width()
                    .height(ROW)
                    .background(if on { c.fill } else { Color::TRANSPARENT })
                    .corner_radius(8.0);
                if !live {
                    return row.accessibility_hidden(true).any();
                }
                row.clickable(move || pick(index))
                    .accessibility_label(item.clone())
                    .accessibility_selected(on)
                    .any()
            })
            .collect();
        scroll(vstack(rows).fill_max_width())
            .scroll_offset(offset)
            .overscroll(Overscroll::WhenScrollable)
            .fill_max_height()
    })
    .weight(weight)
    .any()
}
