# Watercolor engine (plan)

**Status: not built.** Nothing in the program claims to be watercolor. This page is the design for phase 5.

## Goal for the person

Paint spreads while it is wet, gets darker at its edge when it dries, runs into other wet paint, and dries on command.

## Design

- A wet layer holds three more values for each pixel at half size: water, pigment in the water, pigment on the paper.
- Steps, 60 times in a second, only in tiles that are wet: water flows from high to low (shallow water, simplified, with the paper grain as ground), pigment moves with the water, water dries, pigment settles more where water leaves faster (dark edges).
- Settings: water, how fast it dries, spread, grain.
- "Dry layer" ends the simulation. Saving stores the pigment as normal pixels; wet state is stored in its own chunk, which older versions skip.

## Needed first

Compute shaders (`wgpu`), because the steps cost too much on the processor of the test computer. Published work to build on: Curtis et al. 1997, *Computer-Generated Watercolor*.

## Accepted when

Two wet strokes that touch mix; a dry one does not; the simulation runs in 16 ms for a brush of 300 pixels on the test computer; the same strokes give the same picture.
