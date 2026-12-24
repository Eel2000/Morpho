# Controls

This catalogue lists Morpho's controls and the modifiers they share. For each control, it gives its signature, its appearance in the Material 3 look (Android) and the Cupertino look (iOS), and the native control that could host it in a later version. The native column checks that every control has a sensible native counterpart, or is explicitly drawn by Morpho only.

The **Status** columns use three values: *Available*; *Partial*, with what is missing; and *Planned*, not built yet. Signatures are those of `morpho_ui::prelude` and `morpho_ui::view`; the [API reference](https://docs.rs/morpho-ui) documents every option.

Related documents: [API overview](dsl.md), [text input](text-ime.md), [navigation and app services](app-basics.md), [theming and controls](polish.md).

**Contents**

1. [Principles](#1-principles)
2. [Layout and containers](#2-layout-and-containers)
3. [Display](#3-display)
4. [Buttons and selection](#4-buttons-and-selection)
5. [Text input](#5-text-input)
6. [Navigation and presentation](#6-navigation-and-presentation)
7. [Motion](#7-motion)
8. [Common modifiers](#8-common-modifiers)
9. [Accessibility](#9-accessibility)
10. [Theming and previews](#10-theming-and-previews)
11. [Not available yet](#11-not-available-yet)
12. [Design decisions](#12-design-decisions)

## 1. Principles

- **Behaviour and style are separate.** A control's behaviour (state, gestures, keyboard, accessibility) is written once. Its appearance comes from the theme's look: Material on Android and Cupertino on iOS by default.
- **Two levels of platform appearance:**
  - the controls people touch most, where small differences are noticed, follow the platform's design closely: `button`, `text_field` and `secure_field`, `toggle`, the navigation bar, the tab bar, sheets and alerts;
  - the other controls share one design, with the platform's colours, fonts, corner radii and touch feedback.
- **Platform behaviour without app code:**
  - a minimum touch target of 48 dp on Android and 44 pt on iOS: the visible control can be smaller, and the touch area grows around it;
  - text follows the system's text size (Android's font scale, iOS Dynamic Type), up to twice the default;
  - dark mode and reduced motion follow the system. Right-to-left layout is planned.
- **Every control describes itself to screen readers** (TalkBack, VoiceOver): its role, label, value and state (section 9).
- **Common modifiers work on every control** (section 8): layout, drawing, touch, motion and accessibility.

## 2. Layout and containers

| Control | Signature | Notes | Status | Native counterpart (Android / iOS) |
|---|---|---|---|---|
| `vstack`, `hstack`, `zstack` | `vstack((a, b, ..)).spacing(8.0)` | Compose's `Column`, `Row` and `Box` rules; `.alignment(..)`, `.arrangement(..)` | Available | Remain Morpho layouts; their children may be native |
| `spacer` | `spacer()` | An empty child with a weight of 1 | Available | None |
| `flow` | `flow((..))` | Wraps its children onto new lines, for chips and tags | Available | None |
| `scroll` | `scroll(content).axis(Axis::Horizontal)` | Drag and fling; `.scroll_offset(state)` exposes the offset; `.refreshable(..)`; scroll effects (section 7). Past an edge, the content stretches (Material) or bounces (Cupertino); `.overscroll(Overscroll::..)` changes when. Scroll indicators are not drawn yet | Partial | `ScrollView` / `UIScrollView` |
| `list` | `list(items, key, row)` | Lazy and keyed; `.swipe_actions(..)`, `.refreshable(..)`, `.separators(..)`, `.overscroll(..)` | Available | `RecyclerView` / `UICollectionView` |
| `lazy_vstack`, `lazy_hstack` | `lazy_vstack(items, key, row)` | Only the rows near the visible area are built | Available | `RecyclerView` / `UICollectionView` |
| `lazy_vgrid` | `lazy_vgrid(items, key, cell).columns(Columns::Adaptive(120.0))` | A lazy grid; `.spacing(..)`, `.spacing_xy(..)` | Available | `RecyclerView` with a `GridLayoutManager` / `UICollectionView` |
| `for_each` | `for_each(items, key, row)` | Builds every row; for short collections inside stacks | Available | None |
| `layout` | `layout(children, policy)` | A custom layout with a `LayoutPolicy` ([API overview](dsl.md#custom-layouts)) | Available | None |
| `divider` | `divider()` | A hairline separator | Planned | Drawn |
| `canvas` | `canvas(\|ctx, size\| ..)` | Custom drawing: paths, gradients, text, images | Planned | Drawn; hosted in a native view later |

**Pull to refresh:** `.refreshable(move || async move { .. })` on a `scroll` or a `list`. The indicator stays visible until the future completes: Material's circular indicator sliding down from the top, or the iOS activity indicator above the content.

## 3. Display

| Control | Signature | Material | Cupertino | Status | Native counterpart |
|---|---|---|---|---|---|
| `text` | `text("Hi")`, `text(rx!("{n} items"))` | Roboto, Material 3 type scale | San Francisco, iOS text styles | Available | `TextView` / `UILabel` |
| `image` | `image(ImageData::png(BYTES)?)`, `image(Image::url(..))` | | | Partial | `ImageView` / `UIImageView` |
| `icon` | `icon(Icon::Home).icon_size(24.0).color(..)` | Material Symbols | Material Symbols | Available | `ImageView` / `UIImageView` |
| `progress` | `progress()` (indeterminate), `progress_value(fraction)` (0 to 1) | Circular and linear indicators | Activity indicator, thin bar | Available | `ProgressBar` / `UIActivityIndicatorView`, `UIProgressView` |
| `label` | `label("Settings", Icon::Settings)` | Icon and text | Icon and text | Available | Composed |

**Text modifiers:** `.font(Font::..)`, with the styles `LargeTitle`, `Title`, `Title2`, `Title3`, `Headline`, `Body`, `Callout`, `Subheadline`, `Footnote`, `Caption` and `Caption2`, each mapped to the Material 3 and iOS sizes; `.font_size(17.0)`, `.font_weight(FontWeight::SEMIBOLD)`, `.bold()`, `.italic()`, `.font_family("Inter")`, `.color(..)`, `.line_limit(2)`, `.text_align(TextAlign::Center)`. Planned: `.truncation(..)`, `.line_height(..)` and selectable text.

**Fonts:** families bundled with the app, `app(root).font(FontFamily::new("Inter").regular(..).bold(..))`, and a default family with `Theme::font_family(..)`. The system fonts are used otherwise.

**Images:**

- Available: PNG and JPEG from bytes (`ImageData::png`, `ImageData::jpeg`, `ImageData::decode`), and `Image::url(..)` through `morpho-http`, decoded off the UI thread and cached.
- Planned: `Image::asset(..)` and `Image::file(..)` sources, `.placeholder(..)` and `.on_error(..)`, `.content_mode(..)`, and the WebP, GIF and SVG formats.

**Icons:**

- `Icon` provides 50 Material Symbols (`Home`, `Search`, `Settings`, `Person`, `Add`, `Close`, `Check`, `ArrowBack` and others), drawn from their vector paths on both platforms. They are distributed under the Apache License 2.0.
- Line glyphs: `Icon::Glyph(Glyph::CHECK)`.
- Custom icons: `Icon::path(svg_path, width, height)`.
- Planned: SF Symbols on iOS. Apple's licence allows them on Apple platforms only.

## 4. Buttons and selection

### `button`

```rust
button("Save", save)
button("Delete", delete).role(Role::Destructive)
button("Continue", next).button_size(ButtonSize::Large).fill_max_width()
button("Send", send).disabled(draft.with(|d| d.is_empty()))
```

| `ButtonStyle` | Material 3 | Cupertino |
|---|---|---|
| `Filled` (default) | Filled button | Prominent bordered button, with a soft shadow |
| `Tonal` | Filled tonal button | Bordered button |
| `Elevated` | Elevated button, which rises while pressed | Light button with a soft shadow |
| `Outlined` | Outlined button | Thin outline |
| `Text` | Text button | Tinted text, without border |
| `Plain` | The label alone, with a ripple | The label alone, with a highlight |

- `.button_size(ButtonSize::Small)`, `Regular` (the default) or `Large`.
- `.disabled(true)` ignores taps, and draws the button at 38% opacity in the Material look and in the secondary colour in the Cupertino look.
- `.role(Role::Destructive)` uses the error colour on Android and red on iOS. `Role::Cancel` marks the action that dismisses an alert or a dialog.
- Press feedback: the Material ripple, or the iOS dimming and spring, depending on the look. `.press_effect(..)` replaces it (section 8).
- Elevation is part of each style; `.elevation(dp)` changes it.
- Colours per button: `.background(..)`, `.color(..)`, `.corner_radius(..)`.
- Planned: buttons with only an icon (`button(Icon::Add, ..)`), and custom styles through a trait, as in SwiftUI. `ButtonStyle` is an enum today.

Native counterpart: `MaterialButton` / `UIButton` with its configuration API.

### `toggle`

```rust
toggle("Dark mode", dark)
toggle("Accept the terms", accepted).toggle_style(ToggleStyle::Checkbox)
```

| Style | Material | Cupertino | Native counterpart |
|---|---|---|---|
| `Switch` (default) | Material 3 switch; the thumb slides and grows on a spring | iOS switch | `MaterialSwitch` / `UISwitch` |
| `Checkbox` | Material checkbox; the mark grows in | A circle with a check mark, as in Reminders (iOS has no checkbox) | `MaterialCheckBox` / drawn |

### `radio_group`

```rust
radio_group(size, [("Small", Size::S), ("Medium", Size::M), ("Large", Size::L)])
```

Material radio buttons on Android; on iOS, a list with a check mark on the selected row. Native counterpart: `RadioGroup` / drawn.

### `picker`

```rust
picker(sort, [("Newest", Sort::Newest), ("Popular", Sort::Popular)]).picker_style(PickerStyle::Segmented)
picker(country, countries)                                   // PickerStyle::Menu
```

| Style | Material | Cupertino | Native counterpart |
|---|---|---|---|
| `Menu` (default) | Exposed dropdown menu | Pop-up button with a menu | `Spinner` / `UIButton` with a `UIMenu` |
| `Segmented` | Segmented button | Segmented control; the selection slides on a spring | `MaterialButtonToggleGroup` / `UISegmentedControl` |

A wheel style is planned for a later version.

### `slider`

```rust
slider(volume, 0.0..=1.0).step(0.1).on_editing_changed(|editing| ..)
```

The Material 3 slider and the iOS slider. `.on_editing_changed(..)` reports when a drag starts and ends. Native counterpart: `Slider` / `UISlider`.

### Date and time pickers

```rust
let birthday = state(None::<Date>);           // empty until a day is chosen
let reminder = state(Time::new(9, 30).unwrap());

date_picker("Birthday", birthday).range(..=Date::today())
date_picker("Trip", trip).date_picker_style(DatePickerStyle::Graphical)
time_picker("Reminder", reminder).minute_interval(5)
```

| Style | Material 3 | Cupertino | Native counterpart |
|---|---|---|---|
| `Compact` | A field that opens the modal date picker | A rounded button that opens the calendar | `MaterialDatePicker` / `UIDatePicker` (`.compact`) |
| `Graphical` | Docked calendar | Inline calendar | `CalendarView` / `UIDatePicker` (`.inline`) |
| Time | Clock dial dialog | A rounded button that opens columns of hours and minutes | `MaterialTimePicker` / `UIDatePicker` (`.time`) |

- The selection is a `State<Date>` or a `State<Option<Date>>` (`Time` for times).
- On Android the choice is set by OK; the pencil or keyboard button in the dialog lets you type the value instead. On iOS each tap sets it.
- `.range(..)` takes any range of dates; the days, months and years outside it are grey. Without one, the years are 1900 to 2100.
- `Date` and `Time` are small types: `Date::today()`, `Date::new(2026, 12, 21)`, `"2026-12-21".parse()`, `.add_days(7)`, `.localized()`. The `chrono` feature of `morpho-ui` converts them to and from `chrono::NaiveDate` and `NaiveTime`.
- Names, the order of a date, the first day of the week and the 12- or 24-hour clock follow the phone's settings.
- Planned: a wheel style, a range of dates, digits other than 0 to 9.

### File and folder pickers

```rust
use morpho_ui::files::{files, FileFilter};    // the `files` feature

let files = files();                          // in a component's body
spawn(async move {
    let filter = FileFilter::images().types(["application/pdf"]).extensions(["md"]);
    if let Some(file) = files.pick_file(filter).await {
        let bytes = file.read().await;
    }
});
```

These are the system's own screens, not drawn by Morpho: they reach files the app could not read otherwise, such as other apps' documents and cloud storage, and need no permission.

| Call | Gives | Android | iOS |
|---|---|---|---|
| `pick_file(filter)` | `Option<PickedFile>` | `ACTION_OPEN_DOCUMENT` | `UIDocumentPickerViewController`, opening in place |
| `pick_files(filter)` | `Vec<PickedFile>` | The same, with `EXTRA_ALLOW_MULTIPLE` | The same, with multiple selection |
| `save_file(name, filter)` | `Option<PickedFile>`, empty, to write to | `ACTION_CREATE_DOCUMENT` | The picker, exporting a file |
| `pick_folder()` | `Option<PickedFolder>` | `ACTION_OPEN_DOCUMENT_TREE` | The picker, on folders |

- `None`, or an empty list, means that the user closed the picker.
- `FileFilter` takes MIME types (`.types(["image/*"])`), extensions (`.extensions(["md", "csv"])`), or both; `images()`, `videos()`, `audio()`, `pdf()` and `text()` are shortcuts, and `FileFilter::new()` offers every file.
- Android's picker cannot filter by extension, so it also offers files whose type it does not know. If the user picks one that does not match, using it gives `FileError::WrongType`; `file.check()` tells sooner.
- A `PickedFile` has a `name()`, a `size()` and a `mime_type()` (the last two when the provider knows them), and `read()`, `open()` (piece by piece) and `write(..)`.
- A `PickedFolder` has `list(filter)`, `file(name)`, `read(name)`, `create(name)` and `delete(&file)`. `keep()` returns a string to store, which `files.reopen(&kept)` turns back into the folder after a restart.
- The desktop preview has no pickers: there, each one is closed at once.

## 5. Text input

The full design is described in [Text input](text-ime.md).

| Control | Signature | Notes | Status | Native counterpart |
|---|---|---|---|---|
| `text_field` | `text_field(state)` | The platform keyboard with composition (IME), selection handles, the magnifier, the edit menu | Available | `TextInputEditText` / `UITextField` |
| Text area | `text_field(state).multiline(3).max_lines(8)` | Grows from 3 to 8 lines, then scrolls its text; a drag that reaches its end continues on the page | Available | `UITextView` |
| `secure_field` | `secure_field(state)` | Hides the text; no cut or copy. A button to reveal the text is planned | Partial | The same, in secure mode |
| `search_field` | `search_field(query)` | A search icon and a clear button | Planned | `SearchView` / `UISearchTextField` |

**Text field modifiers:**

- what it shows: `.placeholder(..)`, `.label(..)`, `.supporting_text(..)`, `.error(..)`;
- the keyboard: `.keyboard(Keyboard::Email)`, `.submit_label(Submit::Next)`, `.on_submit(..)`, `.autocorrect(false)`, `.capitalization(..)`;
- the text: `.max_length(..)`, `.filter(..)`, `.font_size(..)`, `.color(..)`;
- the style: `.text_field_style(..)`.

Planned: `.focused(state)` and `.content_type(..)` for autofill.

| `TextFieldStyle` | Material 3 | Cupertino |
|---|---|---|
| `Outlined` (default) | Outlined field | Field with a rounded border |
| `Filled` | Filled field with a line under it | Grey rounded field |
| `Plain` | No decoration | No decoration |

- `.label("Email")` floats in the Material look: it sits inside the empty field, and moves onto the outline when the field is focused or filled. In the Cupertino look, it replaces a missing placeholder.
- `.supporting_text(..)` shows a line of help under the field.
- `.error(..)` draws the field in the error colour, and shows its message in place of the help text.

## 6. Navigation and presentation

### `navigation_stack`

```rust
navigation_stack(home())
    .destination(|route: Route| match route {
        Route::Detail(id) => detail(id).any(),
        Route::Settings => settings().any(),
    })

// Inside a screen:
view.navigation_title("Inbox")
    .toolbar([button("Edit", edit)])
let nav = use_navigator::<Route>();
nav.push(Route::Detail(id));
nav.pop();
```

| | Material 3 | Cupertino |
|---|---|---|
| Bar | Top app bar with a back arrow | Navigation bar with a back chevron |
| Push transition | Shared axis | Slide from the right |
| Back | The system's back gesture and button | The edge swipe and the back button |
| Native counterpart | `MaterialToolbar` and fragments | `UINavigationController` |

- Routes are typed. The stack's path can also be owned by the app, `navigation_stack(home()).path(path_state)`, to push, pop or replace screens from code and from deep links.
- `Navigator` has `push`, `pop`, `pop_to_root`, `set_path`, `path` and `depth`.
- `.navigation_bar_hidden(true)` hides the bar.
- Planned: large titles, and icons and leading items in the bar.

### `tab_view`

```rust
tab_view((
    tab("Home", Icon::Home, home()),
    tab("Search", Icon::Search, search()),
    tab("Profile", Icon::Person, profile()).badge(move || unread.get()),
))
.selection(current_tab)
```

The Material navigation bar, where the indicator behind the selected tab grows in on a spring, and the iOS tab bar. Each tab keeps its own screens, scroll position and state. `.selection(state)` lets the app read and change the selected tab. Native counterpart: `BottomNavigationView` / `UITabBarController`.

### Sheets

```rust
view.sheet(show_filters, filters)
    .detents([Detent::Medium, Detent::Large])
    .interactive_dismiss(true)
view.sheet_item(selected, |item| details(item))
view.full_screen_cover(show, onboarding)
```

The Material modal bottom sheet and the iOS sheet, with detents and a grabber. The user can drag a sheet to resize or close it. Native counterpart: `BottomSheetDialogFragment` / `UISheetPresentationController`.

### `alert` and `confirmation_dialog`

```rust
view.alert(
    show_delete,
    "Delete this message?",
    [
        button("Delete", delete).role(Role::Destructive),
        button("Cancel", || {}).role(Role::Cancel),
    ],
)
.message("This cannot be undone.")

view.confirmation_dialog(show_share, "Share", [button("Copy link", copy), button("Cancel", || {}).role(Role::Cancel)])
```

The buttons are any `IntoIterator<Item = Button>`: an array or a `Vec`.

| | Material 3 | Cupertino | Native counterpart |
|---|---|---|---|
| `alert` | Dialog | Alert | `MaterialAlertDialogBuilder` / `UIAlertController` (`.alert`) |
| `confirmation_dialog` | Bottom sheet of actions | Action sheet | `BottomSheetDialog` / `UIAlertController` (`.actionSheet`) |

### `menu`

```rust
menu(Icon::MoreVert, (
    button("Edit", edit),
    button("Delete", delete).role(Role::Destructive),
))
```

The trigger is an icon, a text or a label; the items are an array, a `Vec` or a tuple of buttons. The Material dropdown menu and the iOS pull-down menu, whose rows turn grey while pressed. Native counterpart: `PopupMenu` / `UIMenu`. Context menus opened by a long press are planned.

## 7. Motion

- **Animated values:** `animate(target, Animation::spring())` in a component returns the value for the current frame. Numbers, colours, sizes, pairs of numbers and insets can be animated (`Animatable`).
- **Kinds of animation:**
  - `Animation::tween(seconds)`, along a `.curve(..)`;
  - `Animation::spring()`, with `.stiffness(..)` and `.damping(..)`;
  - Material 3 Expressive springs: `Animation::spatial(MotionSpeed::..)` and `Animation::effects(MotionSpeed::..)`;
  - on any of them: `.delay(..)`, `.repeat(..)` and `.autoreverse()`.
- **Controllers:** `animation_controller(initial)` drives a value from events: `animate_to`, `animate_to_with_velocity` (after a fling), `snap_to` and `stop`.
- **Appearing and disappearing:** `.transition(Transition::fade().and(Transition::slide(Edge::Bottom)))` on a view that is shown and hidden. The transitions are `fade()`, `scale(from)`, `slide(edge)` and `offset(x, y)`.
- **Reduced motion:** when the user asked the system for less motion (`reduce_motion()`), animations jump to their end.
- **Scroll effects:**
  - `.parallax(speed)` moves a view at a fraction of the scroll speed;
  - `.scroll_effect(|phase, effect| ..)` sets the opacity, scale, rotation and offset of a view from its position in the viewport (`ScrollPhase`).
- **Built into the controls:** switches, checkboxes, the segmented control, the floating label, press feedback, sheets and navigation transitions are animated.

## 8. Common modifiers

| Kind | Modifiers | Status |
|---|---|---|
| Layout | `.padding(..)`, `.padding_insets(..)`, `.size(..)`, `.width(..)`, `.height(..)`, `.fill_max_width()`, `.fill_max_height()`, `.fill_max_size()`, `.weight(..)`, `.align(..)`, `.offset(..)`, `.ignores_safe_area()` | Available |
| Drawing | `.background(..)`, `.border(..)`, `.corner_radius(..)`, `.opacity(..)`, `.scale(..)`, `.rotation(..)` | Available |
| Elevation | `.elevation(dp)` (Material 3's two shadows per level), `.shadow(Shadow::new(color).offset(..).blur(..).spread(..))` | Available |
| Touch | `.clickable(..)`; `.press_effect(..)` on buttons and clickable views; `.press_target()`, which draws the press effect on one part of a view | Available |
| Press effects | `PressEffect::ripple()`, `unbounded_ripple()`, `highlight(color)`, `dim(amount)`, `scale(factor)`, `morph(radius)` (Material 3 Expressive's pressed shape), `lift(dp)`, `none()`; combined with `.and(..)`; `.ripple_color(..)` on a ripple | Available |
| Asynchronous work | `.task(async { .. })`, `.task_id(id, async { .. })` | Available |
| Environment | `.theme(..)`, `.provide(..)` | Available |
| Accessibility | `.accessibility_label(..)`, `.accessibility_hint(..)`, `.accessibility_value(..)`, `.accessibility_role(..)`, `.accessibility_hidden(..)`; then `.accessibility_checked(..)` and `.accessibility_selected(..)` | Available |
| Others | `.disabled(..)` on any view (today on buttons only), `.tint(..)`, `.hidden(..)` | Planned |

## 9. Accessibility

- **Semantics.** Every control reports a role to TalkBack and VoiceOver: text, header, button, link, image, text field, switch, checkbox, radio button, slider, tab or progress bar. It also reports its label, value, hint and state (checked, selected, focused, secure).
- **Tappable views** are read as one element, labelled with the text they contain.
- **Modal content.** While a sheet or an alert is shown, only its content is read.
- **What controls say:**
  - toggles say whether they are on or off;
  - radio rows and tabs say whether they are selected;
  - sliders and progress bars give their percentage;
  - navigation bar titles are headers;
  - the back button is read as "Back".
- A double tap runs the element's action, or focuses a text field.
- Planned: adjusting sliders by swiping, scrolling with three fingers, `announce(..)`, and testing with TalkBack and VoiceOver on devices.

## 10. Theming and previews

```rust
app(root)
    .theme(
        Theme::platform()                          // Material on Android, Cupertino on iOS
            .accent(Color::rgb(0x67, 0x50, 0xA4))
            .dynamic_color(true)                   // Android 12 and later: colours from the wallpaper
            .font_family("Inter"),
    )
    .font(FontFamily::new("Inter").regular(INTER).bold(INTER_BOLD))
```

- **The look.** `Theme::material()` or `Theme::cupertino()` uses one look on both platforms. `.appearance(Appearance::Dark)` forces light or dark.
- **Colour roles.** `colors()` returns the Material 3 roles (`primary`, `on_primary`, `surface`, the `surface_container` levels, `outline`, `error` and others) in both looks. In the Cupertino look, each role holds the iOS system colour that plays the same part.
- **Previews.** `#[preview]` shows a component in Visual Studio Code: one panel per component, with devices, light and dark, and Material and Cupertino side by side ([Previews](preview.md)).
- Planned: `.corner_scale(..)`, and one style for a whole part of the screen (`.environment_button_style(..)`).

## 11. Not available yet

| Area | Planned |
|---|---|
| Controls | File and folder pickers, `search_field`, `divider`, `canvas`, a stepper, a wheel picker |
| Navigation | Large titles; icons and leading items in the navigation bar; search in the navigation bar |
| Containers | Grouped settings lists (`form` and `section`); a horizontal pager and carousel |
| Interaction | Context menus on a long press; drag and drop; a snackbar or toast |
| Display | SF Symbols on iOS; selectable text; scroll indicators |
| Styling | A `ButtonStyle` trait for custom button styles |
| Platform views | A web view, a map and a video player hosted inside a Morpho layout ([design](platform-views.md)); a rich text editor |

## 12. Design decisions

| Question | Decision |
|---|---|
| Checkbox on iOS | A circle with a check mark, as in Reminders, because iOS has no checkbox |
| Horizontal pager and carousel | Not part of the first version. A horizontal `scroll` or `lazy_hstack` covers simple carousels |
| `weight` | `.weight(..)` is the layout weight, as in Compose's `Modifier.weight`; `.font_weight(..)` sets the weight of a font |
| Default text field style | `Outlined` in both looks |
| Icons | Material Symbols on both platforms; SF Symbols on iOS later |
| Custom button styles | An enum of six styles, with colours, sizes and press effects; a trait if apps need more |
