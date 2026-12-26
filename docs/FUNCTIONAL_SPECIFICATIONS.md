# Functional specifications

What each feature does, in our own words. The numbers are used in [FEATURE_PARITY_MATRIX.md](FEATURE_PARITY_MATRIX.md), which has the public source, state, tests and limits of each one.

## Program

**P1 Home.** New drawing with own size or twelve presets; list of all drawings with preview, search and two orders. *Accepted when* a saved drawing appears in the list and opens with one click.

**P2 Files of drawings.** Rename, duplicate, delete into a folder, restore, delete for good after a question. *Accepted when* no action can overwrite a file with the same name.

**P3 Saving.** Own format, in the background. The old file stays until the new one is complete. *Accepted when* a drawing that was read is the same in every pixel and setting.

**P4 Recovery.** Every few minutes a copy of each changed drawing. After a crash it opens again, named "(recovered)", and must be saved by the person. *Accepted when* a run that ends without closing loses at most the time since the last copy.

**P5 Tabs.** Several drawings at once. Closing one with changes asks first.

**P6 Undo.** Every change, also of layers and selections, is one step with a name. The memory is limited by a setting; the oldest steps go first.

**P7 Settings and shortcuts.** Look, size of the interface, folders, undo memory, pressure curve, fingers, left-handed. Every command can get other keys; keys that are in use are refused.

## View

**V1 Zoom, move, turn, mirror.** 2% to 6400%. The place under the pointer or between the fingers stays there. Mirroring changes only the view. *Accepted when* painting hits the right place in every view.

**V2 Sharp pixels.** From 200% each pixel of the drawing has hard edges, below it is smoothed.

**V3 Gestures and touch button.** See [UI_UX_SPECIFICATIONS.md](UI_UX_SPECIFICATIONS.md).

## Painting

**B1 Brush.** Prints a tip along a smoothed path. All settings in [BRUSH_ENGINE_SPEC.md](BRUSH_ENGINE_SPEC.md). *Accepted when* the same samples give the same stroke and no gap can be seen at any speed.

**B2 Pressure and speed.** Change size, opacity and flow; a curve in the settings fits the pen to the hand.

**B3 Library.** 27 brushes in 14 groups, search, favorites, pictures of real strokes. New, duplicate, rename, delete, export, import, restore the originals.

**B4 Brush editor.** All settings with a place to try them.

**B5 Eraser.** Any tip. Removes paint; with locked transparency or on the mask it does what fits there.

**B6 Smudge.** Moves the paint that is there, with strength.

**B7 Mixer brushes.** Take up paint from the canvas and mix it with their own color.

**B8 Color.** Ring with a square, three bars, code, two colors, recent colors, own sets, four harmonies, eyedropper with sample size, from one layer or all.

## Layers

**L1 Layers.** Add, delete, duplicate, rename, order by dragging, several at once, hide, lock, lock transparency, opacity. Paper color or no paper.

**L2 Groups.** Can be inside each other, closed, blended as one picture or passed through.

**L3 Blend modes.** 27 modes.

**L4 Clipping.** A layer shows only where the layer below has paint.

**L5 Masks.** Hide without deleting. Painted with every brush: painting hides, erasing shows. Turn off, invert, apply, delete.

**L6 Merge and flatten.** The picture must look the same after it.

## Selecting and changing

**S1 Select.** Rectangle, ellipse, free line, similar color. New, add, take away, keep common part.

**S2 Edge.** Invert, soften, grow, shrink; show as moving line.

**S3 With a selection.** Paint only inside, clear, fill, copy, cut, paste, mask from it, transform.

**T1 Transform.** Move, scale, turn, slant corners, perspective, mirror, exact numbers. A preview while dragging, best quality at the end. Also several layers and groups. Cancel brings everything back.

**T2 Liquify.** Push, twist both ways, pinch, bloat, restore. One layer, within the selection.

**F1 Fill.** Connected or everywhere, tolerance, closes small gaps, goes under soft edges, looks at one layer, all, or reference layers.

**F2 Gradient.** Straight or round, between the two colors.

**F3 Shapes.** Line, rectangle, rounded rectangle, ellipse, triangle, polygon, star; filled or as an outline.

## Precision

**R1 Grid.** Square and isometric, distance, visibility. Shapes and lines snap to it; strokes can follow it.

**R2 Symmetry.** Vertical, horizontal, both, turning and mirrored turning with 2 to 24 copies; middle and angle can be changed.

## Pictures

**I1 Import.** PNG, JPEG, WebP, TIFF, BMP, GIF (first picture): open as a drawing, place as a layer, drop, paste.

**I2 Export.** PNG and TIFF with 8 or 16 bits, WebP, JPEG with quality, BMP. Transparent or with paper, 5% to 400%.
