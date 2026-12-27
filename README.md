# SketchCraft

A program for drawing and painting on Windows, written from scratch in Rust.

**[Download SketchCraft for Windows](https://github.com/yusufiskandar712/sketchcraft/releases/latest/download/SketchCraft-setup.exe)**

- 27 brushes with pressure, taper, scatter, grain, smudging and color mixing. Every setting can be changed and tried out.
- Layers, groups, masks, clipping, 27 blend modes.
- Selections, transformation with perspective, liquify, fill that closes gaps, gradients, shapes.
- Symmetry with up to 24 copies, square and isometric grids that strokes can follow.
- Its own safe file format, recovery after a crash, export to PNG, JPEG, WebP, TIFF and BMP.
- Works without an account and without the internet.

SketchCraft is an independent community project for the open-source creative apps of [ArtCraft](https://github.com/storytold/artcraft). It is not an official ArtCraft app.

SketchCraft is not made by Adobe and has nothing to do with Adobe. How it was built without copying anything is written in [docs/CLEAN_ROOM_PROTOCOL.md](docs/CLEAN_ROOM_PROTOCOL.md).

## Download

1. Get [SketchCraft-setup.exe](https://github.com/yusufiskandar712/sketchcraft/releases/latest/download/SketchCraft-setup.exe). This link always has the newest version, all versions are under [Releases](https://github.com/yusufiskandar712/sketchcraft/releases).
2. Start it. The setup is not signed yet, so Windows may warn about an unknown publisher. **More info** and then **Run anyway** starts it.

It is made for Windows 11 with a 64-bit Intel or AMD processor. Windows 10 has not been tried. The setup needs no administrator rights, adds SketchCraft to the start menu and opens `.sketchcraft` files with it. Removing the program keeps all drawings and settings.

## State

Version 0.1.0. Painting, layers and editing work. Vector layers, watercolor, oil, text, animation and PSD files are **not** built yet; the program has no buttons for them. The complete list is in [docs/FEATURE_PARITY_MATRIX.md](docs/FEATURE_PARITY_MATRIX.md), what is known to be wrong in [docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md).

## Build and start

Needs Rust 1.95 or newer.

```
cargo run --release -p sketchcraft
```

The program is one file, `target/release/sketchcraft.exe`. It can also open files: `sketchcraft picture.png drawing.sketchcraft`.

Drawings are stored in `Documents\SketchCraft` (Settings > Folder for drawings), settings in `%APPDATA%\SketchCraft`. To keep everything in another place, set the environment variable `SKETCHCRAFT_HOME` to a folder.

The installer: `./installer.sh` builds the program and writes `dist/SketchCraft-<version>-setup.exe`. It needs [Inno Setup](https://jrsoftware.org/isinfo.php) 6.7. GitHub does the same and publishes the setup when a new version number in `Cargo.toml` is pushed, see [release.yml](.github/workflows/release.yml).

The scripts `test.sh`, `check.sh`, `capture.sh`, `licenses.sh` and `installer.sh` are for Git Bash and set the paths of the Rust installation on the computer where SketchCraft is made. On other computers `licenses.sh` and `installer.sh` use the normal Rust installation; for the tests use `cargo test` directly.

## First steps

1. Choose a size on the home screen.
2. Paint. `B` brush, `E` eraser, `S` smudge, `[` and `]` change the size, Alt picks a color.
3. Wheel zooms, Space moves the drawing, Shift and Space turn it.
4. `Tab` hides everything except the drawing.

All keys are in Settings > Shortcuts and can be changed there.

## Where things are

| Folder | Content |
| --- | --- |
| `crates/core` | The engine: brushes, layers, files. No windows, no user interface |
| `crates/app` | The program |
| `docs` | Requirements, specifications, architecture, tests, clean-room log |

Start with [docs/SYSTEM_ARCHITECTURE.md](docs/SYSTEM_ARCHITECTURE.md).

## License

MIT, see [LICENSE](LICENSE). Libraries: [docs/DEPENDENCY_LICENSES.md](docs/DEPENDENCY_LICENSES.md).
