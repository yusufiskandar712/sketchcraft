# Security

SketchCraft has no network code, no accounts and no scripts. What can be dangerous is a file from somebody else.

| What comes in | Protection |
| --- | --- |
| `.sketchcraft` files | Sizes checked before memory is used, checksums, limit for unpacked data, unique layer numbers, limit for nesting. 3000 randomly damaged files in every test run |
| Pictures | Decoded by the `image` crate in safe Rust, at most 1 GiB of memory, size limits of the canvas |
| Brush and settings files | JSON with fixed types; every number is brought into its range |
| Names of drawings | Cleaned before they become file names: no path parts, no reserved Windows names |
| Dropped files | Treated like opened files; nothing is ever run |

Both crates contain no `unsafe` code of their own.

Files are replaced only by a rename after the new data is on the disk. "Delete" moves a drawing to the folder `Deleted`; only "Delete for good" removes it, after a question.

Not protected: the program trusts its own settings folder and the system. Files are not encrypted.
