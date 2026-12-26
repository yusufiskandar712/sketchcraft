# Design system

The values are in `crates/app/src/theme.rs`, the symbols in `icons.rs`, the controls in `widgets.rs`. This page explains why.

## Idea

The artwork is the only colorful thing on the screen. The chrome is neutral gray, because a tinted surround changes how the eye sees colors. One accent, **viridian** (a green pigment that painters know), shows what is chosen. Nothing else uses it.

## Colors

| Role | Dark | Light |
| --- | --- | --- |
| Panel | `#1E1E21` | `#F6F6F7` |
| Around the canvas | `#2B2B2E` | `#D9D9DC` |
| Fields, buttons | `#2A2A2E` | `#E9E9EC` |
| Under the pointer | `#36363B` | `#DEDEE2` |
| Lines | `#37373C` | `#D4D4D9` |
| Text | `#E9E9EC` | `#1D1D21` |
| Less important text | `#9C9CA6` | `#62626C` |
| Accent | `#2BB597` | `#0B7F68` |
| Chosen (background) | `#1F443C` | `#CBE7E0` |
| Problem | `#F0776C` | `#B3261E` |

A test checks the contrast of WCAG 2.1 AA: 4.5 for text on every background it is used on, 3 for symbols.

## Type

Segoe UI and Segoe UI Semibold, read from the Windows fonts folder at the start, never shipped. If they are missing, the fonts of egui are used. Body 13, small 11, titles 13 semibold, headings 17 to 22 semibold.

## Shape and space

Steps of 4 and 6 points. Corners: 5 to 7 for controls, 8 to 10 for menus and cards. Shadows only under things that float.

## Symbols

Lines on a 24 × 24 grid, 1.55 thick, no fills except dots. They are short text descriptions, drawn at any size without pictures. The logo and the program icon are a penguin on turquoise, supplied by the owner. The sizes in `crates/app/icon` are made from the picture of 1254 pixels with transparent corners. `file_icon.rs` puts all of them into the program file, the window and the logo use the one of 256 pixels.

## Controls

- **Bar**: one line that holds the name, the value and the slider. Drag it, use the arrow keys, or double-click to type. It needs half the room of a label with a slider, which matters with twenty brush settings.
- **Choices** for up to four options, a menu for more.
- **Toggle** for on and off. It works at once; there is no "Apply".
- Every control has a name for screen readers. The user interface tests find controls by these names, so a missing name breaks a test.

## Words

Plain words, sentences without blame, no exclamation marks. A message says what happened and what is still safe: "This file is damaged. 2 of its parts could not be read; everything else is here."
