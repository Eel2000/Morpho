# M4 on the iOS simulator

Proof of the M4 check on iOS: the gallery from the top of the M4 stack (`feat/m4c-toggles`, #76 to #87) with `staging` merged in (#86, the M3 iOS fixes), run on the **iPhone 16 Pro simulator (iOS 18.2)** in the Cupertino look on 2026-12-11, branch `fix/m4-ios`. Every screenshot below is from that run.

Built and run with:

```bash
cargo xtask ios run --app gallery
```

Light and dark were switched while the app ran:

```bash
xcrun simctl ui booted appearance dark
```

The fixes this check led to are listed in [progress.md](../progress.md) ("M4 on the iOS simulator").

## Controls, light and dark

The same screen, switched from light to dark while it was open. The switch and slider thumbs are white discs with a hairline edge and a soft shadow, the checkbox is round (ticked in the dark capture), and the bar title fits on one line with "…".

| Light | Dark (switched live) |
|---|---|
| <img src="images/ios-m4-controls-light.png" width="260" alt="Toggles page in light mode: green switch, round empty checkbox, slider with a white thumb"> | <img src="images/ios-m4-controls-dark.png" width="260" alt="The same page in dark mode: black page, white text, the checkbox ticked in a blue disc"> |

## Buttons, light and dark

M4's button styles (filled, tonal, outlined, elevated, raised, text, plain, disabled, destructive) and the gallery's own coloured buttons. In dark mode the gallery's accent, tints and the full-width pill change with the system.

| Light | Dark |
|---|---|
| <img src="images/ios-m4-buttons-light.png" width="260" alt="Buttons page in light mode, with soft shadows under the raised and elevated buttons"> | <img src="images/ios-m4-buttons-dark.png" width="260" alt="Buttons page in dark mode: a light pill with a dark label"> |

## Home, dark

The home list was built in light mode and stayed open through the switch: its page, cards, titles and notes are now dark.

<img src="images/ios-m4-home-dark.png" width="260" alt="Gallery home list in dark mode: dark cards with white titles and grey notes">

## Also checked

- **Text:** sizes, weights, the muted caption and the accent in both appearances.
- **Animations:** the Grow animation and the Hide transition run on the display link.
- **Buttons:** the disabled button ignores taps; filled buttons shrink and spring back when pressed.
- **Back to light:** switching back while the app runs redraws every screen at once, with no touch needed.

## Found and fixed

- **Dark mode left pages white.** A navigation page took its background once, when it was made, so a page made in light mode stayed white after the switch while its text turned white. The stack now repaints its pages when it is rebuilt (test `a_navigation_page_turns_dark`).
- **The gallery's colours were constants** (light cards, ink, accent), so dark mode put white titles on light cards. They are now functions that pick light or dark.
- **`0x1C1B1F` is `Color::TEXT`.** Text in that exact colour follows the theme, so a dark label in that colour turned white in dark mode. The gallery's label on ink uses another dark; core gained `a_label_colour_wins_over_the_style`.
- **The M3 iOS fixes had not reached M4:** the square outline around the switch thumb, a slider thumb nearly invisible on white, two-line bar titles. They came with merging `staging`. M4's `.shadow(Shadow::..)` replaces #86's `.shadow(blur, y, color)`.
- **The checkbox was square on iOS:** M4's animated checkbox drew its outline on the square box around the rounded one. Both looks now outline the rounded box.
- The Buttons note said "ripple"; iOS highlights instead. It now reads "Buttons answer a press".
