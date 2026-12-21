//! The screens the navigation stack can push, with what the home screen
//! says about each.

/// A screen of the gallery: the route its stack pushes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Text styles.
    Text,
    /// Buttons.
    Buttons,
    /// Text fields.
    Fields,
    /// Stacks and alignment.
    Stacks,
    /// Chips.
    Chips,
    /// Switches, sliders and progress.
    Controls,
    /// Date and time pickers.
    Dates,
    /// Tabs.
    Tabs,
    /// Images.
    Image,
    /// Async tasks.
    Async,
    /// A lazy horizontal strip.
    Strip,
    /// A lazy grid.
    Grid,
    /// Lists.
    Lists,
    /// Sheets and dialogs.
    Presented,
    /// Sheets that move: detents, drags, covers.
    Moving,
    /// Animations.
    Motion,
    /// Services and files.
    Services,
    /// Work on the I/O thread.
    Background,
    /// HTTP requests.
    Http,
    /// A SQLite database.
    Sqlite,
    /// Permissions and notifications.
    Device,
    /// The system's file and folder pickers.
    Files,
    /// A screen of the navigation demo, this many levels deep.
    Navigation(u32),
}

impl Page {
    /// The sections, in the order the home screen lists them.
    pub const SECTIONS: [Page; 23] = [
        Page::Text,
        Page::Buttons,
        Page::Fields,
        Page::Stacks,
        Page::Chips,
        Page::Controls,
        Page::Dates,
        Page::Tabs,
        Page::Image,
        Page::Async,
        Page::Strip,
        Page::Grid,
        Page::Lists,
        Page::Presented,
        Page::Moving,
        Page::Motion,
        Page::Services,
        Page::Background,
        Page::Http,
        Page::Sqlite,
        Page::Device,
        Page::Files,
        Page::Navigation(1),
    ];

    /// The title of the section, on its row and in its bar.
    pub fn title(self) -> &'static str {
        match self {
            Page::Text => "Text",
            Page::Buttons => "Buttons",
            Page::Fields => "Text fields",
            Page::Stacks => "Stacks",
            Page::Chips => "Chips in a flow",
            Page::Controls => "Toggles, sliders and progress",
            Page::Dates => "Dates and times",
            Page::Tabs => "Tabs",
            Page::Image => "Image",
            Page::Async => "Async",
            Page::Strip => "A lazy strip",
            Page::Grid => "A lazy grid",
            Page::Lists => "Lists",
            Page::Presented => "Sheets and dialogs",
            Page::Moving => "Sheets that move",
            Page::Motion => "Animations",
            Page::Services => "Services and files",
            Page::Background => "Background work",
            Page::Http => "HTTP",
            Page::Sqlite => "SQLite",
            Page::Device => "Permissions and notifications",
            Page::Files => "Files and folders",
            Page::Navigation(_) => "Navigation",
        }
    }

    /// What the section shows: under its title on the home screen, and at
    /// the top of its screen.
    pub fn note(self) -> &'static str {
        match self {
            Page::Text => "Sizes, weight, colour and alignment",
            Page::Buttons => "Buttons answer a press, and so does any view with .clickable",
            Page::Fields => "The platform keyboard, with composition, selection and the magnifier",
            Page::Stacks => "Weights share a row; a zstack layers views and aligns them",
            Page::Chips => "flow wraps its children onto new lines; tap a chip to pick it",
            Page::Controls => "Switches, checkboxes, a radio group, a slider, labels, menus, pickers, a spinner and a progress bar",
            Page::Dates => "A calendar and a clock, in the phone's language and on its 12- or 24-hour clock",
            Page::Tabs => "A tab_view: each tab keeps its screen, its scroll and its state",
            Page::Image => "A PNG bundled with the app, and a JPEG fetched from a URL",
            Page::Async => "A .task that ticks, and a thread that reports progress",
            Page::Strip => "1,000 tiles side by side; only those near the screen are built",
            Page::Grid => "2,000 tiles in as many columns as fit; only the rows near the screen are built",
            Page::Lists => "Swipe a row for its actions, pull down to refresh, pull past an end",
            Page::Presented => "A sheet, an alert and a confirmation dialog over the screen",
            Page::Moving => "Detents, drag to close, a sheet per item and a full-screen cover",
            Page::Motion => "animate, a spring nudged with a speed, and a view that fades and slides in and out",
            Page::Services => "A service the app provides, read with use_ctx, and a note saved to the app's data folder",
            Page::Background => "A job and a stream on the I/O thread, awaited on the UI thread",
            Page::Http => "JSON from a real API over HTTPS, and certificates the phone rejects",
            Page::Sqlite => "A list kept in a database, changed on its own thread, with migrations",
            Page::Device => "The system's permission dialogs, and notifications shown now or later",
            Page::Files => "The system's pickers: open files, save one, and keep a folder",
            Page::Navigation(_) => {
                "Push, pop, pop to root, bar actions, back and the iOS edge swipe"
            }
        }
    }
}
