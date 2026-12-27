# Development log

What was built, what was tested and what the tests found. Newest first. Only results that were really seen are written here.

## 2026-12-28: a new name, and a setup made by GitHub

The program is called SketchCraft now. Before, it was DrawCraft. What people made with it still works: `.drawcraft` files open, brush files with the old name are read, and the settings are copied at the first start. The tests check all three.

When a new version number is pushed, GitHub runs the tests on Windows, builds the setup, installs it once and publishes it ([release.yml](../.github/workflows/release.yml)).

All 122 tests that do not need Windows passed on Linux, and clippy had no notes. The test of the icon in the program file needs Windows.

## 2026-12-26: installer

`installer.sh` makes one setup file of 7.5 MB with Inno Setup 6.7.3. All license texts of the libraries come along in `LICENSES.txt`.

Tested on the development computer with Windows 11, by a script: install, open a drawing by its file type, install over it, remove. While the program runs, setup and removal refuse and change nothing. After removal no file, shortcut or registry entry of the program was left, and drawings were still there. Not tested: another computer, Windows 10, clicking through all pages of the setup by hand.

## 2026-12-26: new program icon

A penguin replaces the drawn D: in the window, the task bar, the home screen and the About page. The program file has an icon in Windows Explorer now, it had none before. A new test asks Windows for each size of it. All 121 tests passed.

## 2026-12-26: tidying up

No change in what the program does. All code has one format now, the linter clippy has no notes left (there were 31), both crates take shared libraries in the same version, and `check.sh` runs the linter. All 120 tests passed again.

## 2026-12-26: version 0.1.0

### Built

Phases 0 to 3 of the [roadmap](ROADMAP.md), and from later phases: symmetry, square and isometric grids, liquify, the touch button. The complete list is in the [feature matrix](FEATURE_PARITY_MATRIX.md).

### Results of the tests

Windows 11 Pro 26200, Rust 1.100.1 (`x86_64-pc-windows-gnu`), Intel Core i7-7500U.

| Part | Passed | Failed |
| --- | --- | --- |
| Engine, unit | 60 | 0 |
| Engine, picture of all brushes | 1 | 0 |
| Engine, editor | 25 | 0 |
| Program, unit and without a window | 34 | 0 |
| **Together** | **120** | **0** |

The program was also started in a real window with `./capture.sh`. It painted a landscape with its own tools, opened the panels, dialogs and settings in both looks, right and left-handed, at 1366 × 768 and 900 × 600, and ended without an error. A look at the pictures found the defects marked with (L).

The release build was started with a picture as its argument. Its window came up after 0.6 seconds, the picture was open in it a few seconds later, and it closed with exit code 0.

What was **not** tested is listed in [KNOWN_ISSUES.md](KNOWN_ISSUES.md), first of all a real pen and a real touch screen.

### Defects found and repaired

Data:

- Saving twice quickly could make two files of one new drawing. Now the second save waits for the first and uses its file.
- "Save all" while quitting could choose the same file for two new drawings with the same name; the second replaced the first. Names that are about to be used now count as used.
- Saving a drawing that was read from a damaged file replaced that file. Now it gets a new name and the damaged file stays.
- The program could end while a file was still being written. Now it waits.

Painting:

- Mixer brushes left half-transparent paint where there was nothing to mix with.

Program:

- Reading the focus while the memory of the user interface was locked stopped the program for good (color field).
- The drawing jumped sideways when the brush panel opened or closed.
- (L) Layers were pushed out of the window when the color panel was open. They now always keep 300 points.
- (L) Dialogs took over the size of the dialog before them.
- (L) Text fields and buttons on the home screen could not be told from the background.

Speed, found with the benchmark (numbers in [PERFORMANCE_BENCHMARKS.md](PERFORMANCE_BENCHMARKS.md)):

- Every print of the brush made whole tiles of the view again, up to 1024 × 1024 pixels of the drawing with all layers. Now only the changed rectangle.
- Rounding down and lengths went through slow library calls for every pixel of a print.
- When the pen went up, brushes with a thin end painted the whole stroke again. Now only the tiles where a print is different.
- Mixer and smudge copied each tile for each print.

Tools:

- `check.sh` did not look at the tests of the engine.

### Decisions

- Pixels are computed on the processor, not on the graphics card. One path for screen, export and tests, and equal results on every computer. The price is in [PERFORMANCE_BENCHMARKS.md](PERFORMANCE_BENCHMARKS.md).
- egui instead of an own user interface library: it brings text, screen reader names and touch input.
- No feature gets a button before it works.
