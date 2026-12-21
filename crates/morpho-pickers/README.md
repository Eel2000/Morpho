# morpho-pickers

Date and time pickers for [Morpho](https://github.com/Eel2000/Morpho), drawn in the platform's look: Material 3's calendar dialog and clock dial on Android, the compact button with its popover on iOS.

```rust
use morpho_ui::prelude::*;

let birthday = state(None::<Date>);
let reminder = state(Time::new(9, 30).unwrap());

date_picker("Birthday", birthday).range(..=Date::today())
date_picker("Trip", trip).date_picker_style(DatePickerStyle::Graphical)
time_picker("Reminder", reminder).minute_interval(5)
```

Apps get it from `morpho-ui`, which re-exports it. Month and day names, the first day of the week, the order of a date and the 12- or 24-hour clock follow the user's settings, which Morpho's hosts read from the system.

`Date` and `Time` are small types of this crate. With the `chrono` feature they convert to and from `chrono::NaiveDate` and `chrono::NaiveTime`.
