# Known issues

## Not tried

- **Real pen and touch screen.** Pressure, palm and gestures are tested with simulated input only. The computer where SketchCraft was made had no such hardware.
- Screens with a scale above 100%, more than one screen.
- Screen readers. All controls have names, but nobody listened to them.
- Windows 10, Windows on ARM.

## Limits

- **No tilt, turning or eraser end of the pen.** The window library (winit through eframe 0.38) reports only place and pressure.
- Colors are sRGB. Pictures with another color profile are read as sRGB; the program says so.
- A selection of a group cannot be transformed. Transform the whole group, or select one layer.
- At most 10 000 pixels on a side and 64 megapixels.
- The history of undo ends when the drawing is closed.
- Names of brushes must be different from each other, because favorites and "Update" use the name.
- The same drawing opened in two running copies of the program: the last one that saves wins.
- English only.

## Slow cases

Numbers are in [PERFORMANCE_BENCHMARKS.md](PERFORMANCE_BENCHMARKS.md). On a laptop with two cores and a drawing of 16 megapixels with ten layers:

- Brushes of 200 pixels and more, and mixer brushes of 100 pixels, are slower than the screen.
- Transforming a full layer shows about three pictures per second. The result is not affected.
- While the mouse moves, one processor thread is busy.

## Folder for drawings

The default is `Documents\SketchCraft` in the folder of the user. When OneDrive has moved the Documents folder, Windows Explorer shows another Documents folder than the one SketchCraft uses. The home screen names the real folder, and Settings can change it.
