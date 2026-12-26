# AERO brand guide

AERO is a browser for Windows that feels light and answers at once. The brand has the same job as the product: stay out of the way, and move well.

## The mark

<p align="center"><img src="../assets/brand/aero-icon.svg" alt="The AERO app icon" width="160"></p>

Two wing sections lean together and form an A. The gap between them is a real thing: on an aircraft, the slot between the wing and its flap lets air through and keeps it attached at low speed. Here it is the space between you and the page.

- The **wing** is the tall shape on the left. It always carries the stronger colour.
- The **flap** is the shorter shape on the right. It is always lighter.
- The **slot** has the same width from top to bottom. It is never closed, filled or outlined.

Keep clear space around the mark equal to the width of the wing. Use it at 16 px and up.

### It takes the colour of your space

<p align="center"><img src="../assets/brand/aero-spaces.svg" alt="The mark in the six space colours" width="720"></p>

In AERO, the window takes the colour of the space you are in. The mark can do the same: the wing uses the space's light-theme colour, the flap its dark-theme colour. Blue is the default, and the only one used for the app icon.

### Files

| File | Use |
| --- | --- |
| [`aero-icon.svg`](../assets/brand/aero-icon.svg) | App icon |
| [`aero.ico`](../assets/brand/aero.ico) | Windows executable, 16 to 256 px |
| [`aero-mark.svg`](../assets/brand/aero-mark.svg) | The mark alone |
| [`aero-logo-light.svg`](../assets/brand/aero-logo-light.svg) | Mark and name, on light backgrounds |
| [`aero-logo-dark.svg`](../assets/brand/aero-logo-dark.svg) | Mark and name, on dark backgrounds |
| [`aero-spaces.svg`](../assets/brand/aero-spaces.svg) | The six colours |
| [`social-preview.png`](../assets/brand/social-preview.png) | Link previews, 1280 × 640 |

Do not rotate the mark, add a shadow or an outline to it, swap the two colours, or rebuild the name in another typeface. The name is always written AERO.

## Colour

| Name | Hex | Role |
| --- | --- | --- |
| Signal | `#2E63E7` | Wing, buttons, focus |
| Slipstream | `#8FB4FF` | Flap, accent on dark backgrounds |
| Sky | `#4F84FF` to `#1D46C4` | App icon, from top to bottom at 160° |
| Haze | `#F5F6FA` | Light surfaces |
| Graphite | `#1A1E24` | Text on light, tooltips |
| Night | `#0C0E12` | Page background in the dark theme |

The six spaces:

| Space | Light | Dark |
| --- | --- | --- |
| Blue | `#2E63E7` | `#8FB4FF` |
| Sage | `#2F7657` | `#7FC8A2` |
| Amber | `#8F5305` | `#E2A857` |
| Coral | `#B84A3F` | `#F08F84` |
| Plum | `#724596` | `#C39BE0` |
| Slate | `#566273` | `#A9B4C4` |

Colour is a tint, not a coat of paint. The window blends 9 to 30 % of the space colour into its surface in the light theme, and 7 to 24 % in the dark one, from top to bottom, with a soft halo of it at the bottom. One accent at a time.

These values live in [`src/ui/theme.rs`](../src/ui/theme.rs), which is the source of truth.

## Type

AERO uses **Segoe UI Variable**, the typeface of Windows 11, and falls back to Segoe UI. Text is set at 12 to 13 px in the shell, in weights from 500 to 650, slightly tightened. Titles in pages go up to 31 px; the welcome goes larger. No second typeface.

The letters of the name are drawn for AERO and are not a font.

## The tide

One material introduces AERO: blue ink moving over luminous white paper. It wraps around the mark, which stays porcelain white because the ink never covers it.

- **The ink is computed, not filmed.** The installer and the welcome solve the same fluid, frame after frame, from one source: `src/ui/tide/tide.glsl`. The mark really pushes it aside.
- **It takes the accent.** Choosing a colour sends a wave of it across the page. In the dark theme, the same ink glows on Night.
- **It tells the truth.** The figure on the card is the real progress, and the ink spreads over the desktop with it.
- **One big moment.** When AERO is ready, the ink is drawn into the mark, a tide covers the whole screen, and it goes out over the real window. Nothing else tries to impress.
- **Sound, once.** Five notes play when the installer opens, and the picture moves on them. Nothing in AERO makes a sound after that.
- **No thin lines, no cards, no second illustration.** Folds are wide and soft. Text sits directly on the paper.
- If Windows animations are turned off, or the graphics card is too slow, the same picture stands still.

AERO speaks French when Windows is in French, and British English everywhere else. Settings can choose either.

## Shape and layout

- One continuous surface, with the page floating on it: 8 px margin, 12 px corners, a soft halo. Navigation and address sit at the top of the page card, as plain text rather than a field.
- Rounded rows in the sidebar (11 px), square window buttons in the corner, because that is how Windows does it.
- Icons are [Lucide](https://lucide.dev), stroke only, between 1.5 and 2 px. The window buttons use the icons supplied by Windows.

## Motion

Movement explains where things go. It is never decoration.

- The sidebar folds in 380 ms, floats in over the page in 300 ms and leaves in 180 ms. List rows move in 300 ms. The springs do not bounce.
- What you asked for appears first, then the movement finishes.
- If Windows animations are turned off, nothing moves.

### Cruise and Glide

AERO flies in two ways, named after flight. Use the names as they are, with a capital, and never "eco", "gaming" or "performance mode".

- **Cruise**, engines running: movement, translucent backdrop, recent tabs back at once. The default.
- **Glide**, engines off: opaque colours, nothing moves, tabs unload after a minute. The glider in the sidebar takes the accent colour, and tabs that are asleep have a faded icon.

## Voice

Short, plain and exact. Say what happens: "Added to favourites", not "Success!". An error says what went wrong and what to do next, and does not apologise. Publish the number that got worse next to the ones that got better.
