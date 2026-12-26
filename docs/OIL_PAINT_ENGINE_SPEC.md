# Oil paint engine (plan)

**Status: not built.** The mixer brushes of version 0.1 mix colors on the canvas but have no height and no light. They are called "Mixer", not oil.

## Design

- One more value for each pixel: height of the paint.
- The brush has bristles, each with its own load of paint. A print moves paint between bristle and canvas, depending on pressure and height.
- Light from one side is computed from the height when layers are composited. It can be turned off for each layer.
- Colors mix by pigment (Kubelka-Munk with few wavelengths), so blue and yellow give green.

## Needed first

The mixer brushes (done), compute shaders, a new chunk for the height in the file.

## Accepted when

Blue over wet yellow gives green; ridges follow the bristles; a brush runs out of paint and can be loaded again; saving keeps the height.
