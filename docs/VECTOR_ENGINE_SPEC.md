# Vector engine (plan)

**Status: not built.** Shapes of version 0.1 become pixels at once.

## Design

- A vector layer holds a list of strokes: samples with pressure, brush, color. The outline is computed from the samples and drawn at the zoom that is shown, so it is always sharp.
- The coverage code of `raster.rs` already fills outlines exactly and can be used again.
- Erasing cuts outlines; a second mode removes whole pieces between crossings.
- Tools: round, flat and tapered brush, point editing, joining, turning into pixels.
- Export to SVG as filled paths.

## Accepted when

A line drawn at 10% zoom is sharp at 6400%; an SVG opens in two other programs with the same shape; undo and saving work as for pixels.
