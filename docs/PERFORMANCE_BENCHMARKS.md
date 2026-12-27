# Measured speed

Only measured numbers. To repeat: `cargo run --release -p sketchcraft-core --example bench`, with nothing else running. It takes about a minute.

## Computer

Laptop from about 2017: Intel Core i7-7500U (2 cores, 4 threads, 2.7 GHz), 8 GB memory, Windows 11 Pro, plugged in, power plan "Balanced". The engine uses only the processor.

## Engine, 2026-12-26, version 0.1.0

Drawing of 4000 × 4000 pixels with 10 painted layers, each with a different blend mode. This is meant to be a hard case.

A frame of a stroke is: four samples of the pen, painting, and refreshing what changed on a screen that shows the whole drawing. The simulated pen crosses the drawing in one second, about 8000 pixels per second. "Pen up" is the time after the last sample until the finished stroke is on the screen.

| Brush | Frame, middle value | Frame, worst | Pen up |
| --- | --- | --- | --- |
| Studio liner, 12 px | 5.2 ms | 9.4 ms | 19.2 ms |
| Soft round, 100 px | 11.1 ms | 20.4 ms | 11.8 ms |
| Bristle mixer, 100 px | 18.2 ms | 26.3 ms | 16.6 ms |
| Flat gouache, 200 px | 38.8 ms | 89.3 ms | 32.8 ms |
| Soft round, 800 px | 75.6 ms | 113.1 ms | 73.4 ms |

A screen with 60 pictures per second has 16.7 ms for each. Fine and middle brushes stay below that; mixers of 100 px and large brushes do not and follow the pen with a visible delay in such a drawing.

| Other work on the same drawing | Time |
| --- | --- |
| Undo and redo together | 0.7 ms |
| Preview while a full layer is transformed | 313 ms |
| Fill the whole drawing | 628 ms |
| Put all layers together, on one core | 668 ms |
| Open, without reading the disk | 1.3 s |
| Save, without writing to the disk | 1.6 s, in the background |

The file has 184 MB. The highest memory use of the whole measurement, with the history of all strokes, was 1.27 GB.

**How reliable this is.** Two runs gave 62 and 39 ms for a frame of "Flat gouache", although nothing that this frame uses had changed between them. A small laptop gets warm and slows down. Differences below about a third mean nothing.

## What the measurement changed

| What | Before | After |
| --- | --- | --- |
| Pen up, Studio liner | 316 ms | 19 ms |
| Preview of a transformation | 511 ms | 313 ms |
| The whole benchmark | 109 s | 50 s |

The first numbers for frames of a stroke are not in this table, because the benchmark put layers together on one core at that time. The program uses all cores while painting.

## Program

Time to build one frame of the user interface while nothing changes, in the test build, over the 22 scenes of the capture tour: 0.1 to 1.9 ms.

The release build shows its window after 0.6 seconds. In a second without mouse or keyboard the program uses no processor time and draws no frame (measured in the test build and in the release build). While the mouse moves over the window it draws up to 60 frames per second, and the process then keeps about one of the four threads busy. That is far more than the frames of our own code need. The likely reason is the graphics driver waiting for the screen; this was not examined.

## Not measured

- The delay from a real pen to the screen. That needs a pen and a fast camera.
- Speed on other computers, and with a high-resolution screen.
- Memory during a session of several hours.
