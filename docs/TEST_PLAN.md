# Test plan

Run `./test.sh` for everything, `./test.sh sketchcraft-core` or `./test.sh sketchcraft` for one part.

| Kind | Where | What it checks |
| --- | --- | --- |
| Before each commit | `cargo fmt --all`, then `./check.sh --tests` | One format for all code (`rustfmt.toml`), no notes from the linter clippy |
| Unit | in the modules of both crates | Math, blend modes against values computed by hand, file parts, settings, names |
| Engine | `crates/core/tests/editor.rs` | Each command of the editor on small drawings, with undo; a long run of random commands, after which undo must lead back to the start and the file must read back the same |
| Picture | `crates/core/tests/golden.rs` | All brushes painted with fixed input, compared with an accepted picture. `SKETCHCRAFT_BLESS=1` accepts a new one; look at it first |
| Damaged files | `format.rs`, `image_io.rs` | Thousands of random changes in files. Nothing may crash or use much memory |
| Program | `crates/app/src/ui_tests.rs` | The whole program without a window. Controls are found by their names for screen readers. Mouse, pen with pressure, palm, fingers, keys, files, recovery |
| Looking | `./capture.sh name` | A real window outside of the screen goes through 22 scenes and stores pictures, which a person looks at |
| Speed | `cargo run --release -p sketchcraft-core --example bench` | Numbers for [PERFORMANCE_BENCHMARKS.md](PERFORMANCE_BENCHMARKS.md) |

## By hand, not done yet

These need hardware that was not there:

- A real pen: pressure, hover, the button of the pen, the eraser end.
- A real touch screen: gestures with two to four fingers, palm.
- Screens with 150% to 300% scale and two screens with different scales.
- Narrator or NVDA reading the panels.
- A drawing session of several hours.
