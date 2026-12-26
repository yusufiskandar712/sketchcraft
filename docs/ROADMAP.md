# Roadmap

| Phase | Content | State |
| --- | --- | --- |
| 0 | Clean-room rules, feature list, architecture | Done |
| 1 | Program, home screen, workspace, canvas, input, files | Done, except tilt of the pen: the window library does not report it |
| 2 | Brush engine, presets, library, colors, eraser, smudge, undo | Done |
| 3 | Layers, blend modes, masks, selections, transformation, fills | Done |
| 6 (part) | Symmetry, square and isometric grid | Done |
| 6 (rest) | Perspective guides, free rulers, text | Next |
| 4 | Vector layers and brushes, SVG | Open, plan in [VECTOR_ENGINE_SPEC.md](VECTOR_ENGINE_SPEC.md) |
| 5 | Watercolor, oil | Open, needs compute shaders first |
| 7 | Frames, onion skin, paths, video export | Open |
| 8 | PSD, OpenRaster, PDF; brush import from other formats | Open. OpenRaster first, because its description is public |
| 9 | macOS, Linux, tablets | Open. The engine has no Windows code; the app has little |
| 10 | Installer, signing, translations, user guide | Installer done, the rest open |

Order of the next work: perspective guides and text (needs no new engine), then `wgpu` as the base for phase 5, then vector layers.
