# Brush engine

Code: `brush.rs` (settings), `stroke.rs` (path, prints, putting paint down), `texture.rs` (tips and grains).

## From samples to a path

A sample has a place, a pressure and a time. Smoothing pulls the painted point behind the pen; the path catches up when the pen goes up, so the stroke ends where the pen ended. The path is made of quadratic curves that go from the middle between two points to the middle between the next two, with the point itself as the control point. That gives no corners.

## Prints

The tip is printed at even distances along the path: `spacing × size`, never less than a part of a pixel. For each print:

- size = size × pressure × speed × taper × random
- opacity, flow, angle and roundness work the same way
- scatter moves the print away from the path, `count` prints several at once
- color changes by random hue, saturation and brightness

Random numbers come from SplitMix64, started with the number of the stroke. The same samples give the same stroke, however many arrive in one frame.

The thin end (`taper_out`) needs the length of the stroke. When the pen goes up, the stroke is painted once more from the start.

## Putting paint down

- **Flow** builds up in the buffer of the stroke: `b = b + a (1 − b)`.
- **Opacity** limits the whole stroke when the buffer is put on the layer.
- Blend mode, locked transparency, selection and mask are applied at that moment.

## Tips and grains

Round tips are computed with an exact soft edge. Square, bristle, chalk, sponge, spatter and leaf are pictures of 256 × 256 values, made by code at the start, with smaller versions for small sizes. Grains (paper, canvas, speckle, halftone, lines) belong to the canvas and not to the tip, so strokes next to each other fit together.

## Smudge and mixer

The tip carries the paint it stands on. Each print mixes the carried paint with the canvas and leaves a part of it. `carry` and `new paint` are given for a distance, not for a print, so spacing does not change how far paint goes. A mixer brush adds its own color; where there is no paint yet it paints like any other brush.

## Symmetry

All copies of a print are made before it is put down. One stroke with twelve copies is still one step of undo.

## Limits

Size 0.5 to 1000 pixels. No tilt and no turning of the pen: the window library does not report them. No own pictures as tips yet.
