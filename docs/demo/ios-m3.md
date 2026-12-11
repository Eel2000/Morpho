# M3 on the iOS simulator

Proof of the M3 check on iOS: the gallery and the todo sample from `staging`, run on the **iPhone 16 Pro simulator (iOS 18.2)** in the Cupertino look on 2026-12-10, branch `fix/m3-ios`. Every screenshot below is from that run.

Built and run with:

```bash
cargo xtask ios run --app gallery
```

```bash
cargo xtask ios run --app todo
```

The fixes this check led to are listed in [progress.md](../progress.md) ("M3 on the iOS simulator").

## Navigation

The gallery is a `navigation_stack`. The bar shows the back chevron with the previous screen's title, a trailing action (Home), and long titles cut to one line with "…".

| Home | Pushed (level 2) | Back with the edge swipe |
|---|---|---|
| <img src="images/ios-gallery-home.png" width="220" alt="The gallery home screen: a list of pages, Cupertino look"> | <img src="images/ios-navigation-push.png" width="220" alt="Level 2 pushed: the back chevron reads Navigation"> | <img src="images/ios-navigation-back.png" width="220" alt="Back on level 1 after a swipe from the left edge, its counter still at 2"> |

**Checked:** push, pop, Home (pop to root), the bar's back button and the swipe from the left edge. Level 1 was tapped twice, level 2 pushed, then the edge swipe went back: level 1 still shows "Taps: 2", so covered screens keep their state. The home list keeps its scroll position.

## Sheets and dialogs

| Alert | Confirmation dialog | Sheet |
|---|---|---|
| <img src="images/ios-alert.png" width="220" alt="An iOS alert: Delete this photo? with Cancel and a red Delete"> | <img src="images/ios-action-sheet.png" width="220" alt="An iOS action sheet: Share the gallery, Copy link, Send by email, Cancel"> | <img src="images/ios-sheet.png" width="220" alt="A sheet over a dim scrim with a grabber, a star rating, Close and Done"> |

**Checked:** the alert (Cancel reports "Alert: cancelled"), the action sheet with its separate Cancel, closed by Cancel or a tap outside ("Dialog: cancelled"), and a sheet that sizes itself to its content over a scrim. On the "Sheets that move" page: medium and large detents, drag to close, a sheet per item and the full-screen cover.

## Lists and tabs

| Swipe actions | Tabs |
|---|---|
| <img src="images/ios-swipe-actions.png" width="220" alt="A list row dragged left showing a grey Flag and a red Delete"> | <img src="images/ios-tabs.png" width="220" alt="A tab bar with Feed, Count and Inbox, Inbox showing a badge of 3"> |

**Checked:** a row dragged left shows Flag and Delete as on iOS; Flag and Delete both act on the row; pull to refresh. Tabs: the badge, Feed keeps its scroll and Count its taps while another tab is shown.

## Controls

| Switches, checkbox, radio, slider | Menu, picker, progress | The picker's menu open |
|---|---|---|
| <img src="images/ios-switches.png" width="220" alt="iOS switches with white thumbs and a soft shadow, a circle checkbox, a radio group with a check, a slider"> | <img src="images/ios-controls.png" width="220" alt="Labels, the more menu, the Sort menu, a pop-up picker, a segmented control, a spinner and a progress bar"> | <img src="images/ios-picker-menu.png" width="220" alt="The picker's pop-up menu with a check on Newest, floating on a shadow"> |

**Checked:** switches, the checkbox and the radio group change the summary line; the slider follows a relative drag and ignores taps; the menus open under their button and close on an item; the pop-up picker and the segmented control stay in step; the spinner turns and the bar fills during "Run for 3 seconds".

**Fixed in this check:** the switch thumb had a square outline and the slider thumb was nearly invisible on white; both are now white discs with a hairline edge and a soft shadow. Menus float on a shadow. The bar title "Toggles, sliders and progress" wrapped onto two lines; it is now one line ending in "…".

## Data: images, HTTP, background work

| Image from a URL | HTTP | Background work |
|---|---|---|
| <img src="images/ios-image-url.png" width="220" alt="The bundled PNG logo at three sizes and a landscape photo loaded from a URL"> | <img src="images/ios-http.png" width="220" alt="JSON for rust-lang/rust fetched from the GitHub API: stars, forks, language and time"> | <img src="images/ios-background.png" width="220" alt="A job done on the morpho-io thread and a stream at tick 16 of 50"> |

**Checked:** the bundled PNG and a JPEG from `picsum.photos`; GitHub JSON over rustls with the platform verifier; a job on `morpho-io` awaited on the UI thread, and a stream that ticks to the end (it finished before Stop was tried). Not tried on iOS: the expired and self-signed certificate buttons. Also checked, not shown: async ticks and a thread's progress, the lazy strip and lazy grid flings, a note saved to the data folder, and SQLite (migrations to v2, add and tick on the database thread, the list kept after a relaunch). The Services and SQLite pages show the app's data path, which holds the Mac user name, so they are not saved here.

**Fixed in this check:** a failed image load was silent. On the slow simulator network the 30 s client timeout once left the photo blank with no trace; debug builds now print the error.

## The todo sample

| Active filter, after adding "Go for a run" |
|---|
| <img src="images/ios-todo.png" width="220" alt="The todo sample filtered to Active: four tasks with category chips, 4 left of 5"> |

**Checked:** the seed data from SQLite, the All, Active and Done filters, and the New task sheet: a title typed with the keyboard and the Health category; Add puts the task in the list and the count goes from "3 left of 4" to "4 left of 5".

## Not checked here

An iPhone (`ios run` drives the simulator only), dictation and marked text, `db.watch`. Still open: the iOS menu button uses a vertical ⋮ (iOS uses a horizontal ellipsis), and the "Idle" text in the progress row sits after a zero-size placeholder.
