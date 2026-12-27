# Architecture

```
crates/core   sketchcraft-core   the engine: documents, brushes, compositing, files. No window, no user interface.
crates/app    sketchcraft        the program: egui/eframe window, tools, panels, home screen, background jobs.
```

The app calls the engine through `edit::Editor`. The tests of the engine use the same functions, so everything a person can do can also be tested without a window.

## Pixels

- A layer is a sparse map of tiles, 128 × 128 pixels each (`tiles.rs`). Empty tiles do not exist.
- Tiles are shared (`Arc`). A copy of a whole drawing copies only pointers. A tile is copied when it is changed.
- 16 bits per channel, sRGB-encoded, multiplied by alpha. 16 bits leave no visible steps in soft brushes; sRGB encoding makes blend modes look the way artists know them.

Undo, saving in the background, the state before a live stroke and recovery copies all use the same cheap copy. There is no separate undo code for each command.

## From stroke to screen

1. `canvas.rs` collects every pointer event of a frame, not only the last one, with pressure and time.
2. `stroke.rs` smooths them, makes a curve and places prints of the brush tip at even distances. Random values depend only on the stroke and the number of the print, so a stroke is always the same.
3. Prints go into a buffer for this stroke. The buffer is put on the layer with the opacity of the brush. This is why one stroke does not get darker where it crosses itself.
4. `compose.rs` mixes the layers of the changed area.
5. `session.rs` keeps view tiles of 256 × 256 pixels on the graphics card, at half sizes when zoomed out. Only the changed part of visible tiles is made again, on all processor cores.

## Decisions

| Decision | Why | What it costs |
| --- | --- | --- |
| Rust, egui, one program file | Asked for Rust; one code base for later platforms; the installer only has to copy it | egui looks different from native Windows controls |
| Compositing on the processor | The same result on every computer, testable, fast enough with tiles on the test computer | Very large brushes on many layers are slower than on a graphics card |
| OpenGL (`glow`) to show pictures | Works on old integrated graphics | No compute shaders. Changing to `wgpu` touches only the start of the program, because the canvas uses plain textures |
| Undo by snapshots | One mechanism, tested once, works for everything | Memory; limited by a setting |
| Threads with messages for files | Simple; the window never waits for a disk | – |

## Errors

The engine returns sentences that can be shown to a person. The app shows them at the bottom of the window. A panic in the engine is a bug: random actions and damaged files are part of the tests.
