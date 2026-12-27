# The `.sketchcraft` file, version 1

The program was called DrawCraft at first. That is why the file starts with `DRAWCRFT`. Files that end in `.drawcraft` are the same and can be opened too.

All numbers are little-endian.

```
8 bytes   "DRAWCRFT"
4 bytes   version (1)
chunks    until the end of the file
```

Each chunk:

```
4 bytes   name
8 bytes   length of the data
4 bytes   CRC-32 of the data
n bytes   data
```

| Name | Data |
| --- | --- |
| `HEAD` | JSON: `width`, `height`, `ppi`, `paper` (three numbers from 0 to 1, or null), `next_id`, `layers` |
| `THMB` | PNG of the whole drawing, at most 384 pixels wide or high. Always second, so a list of files only has to read the start |
| `TILE` | Layer number (8), column (4), row (4), then zlib data of 131 072 bytes |
| `MASK` | The same header, then zlib data of 16 384 bytes, one for each pixel. 255 shows the layer |
| `DONE` | Number of `TILE` and `MASK` chunks. If it is missing, the file is not complete |

`layers` goes from the bottom to the top. A layer has `id`, `name`, `visible`, `opacity`, `blend`, `locked`, `alpha_lock`, `clip`, `reference`, `mask` (`{"enabled": true}` or null) and, for groups, `layers`.

A `TILE` covers 128 × 128 pixels. Its bytes are sorted: the high bytes of all red values, then green, blue, alpha, and then the same for the low bytes. Values are 16 bit, sRGB, multiplied by alpha.

## Rules for reading

- A version that is higher than the known one: refuse, do not guess.
- An unknown chunk: skip it.
- A chunk with a wrong CRC or a tile outside of the canvas: leave it out, count it, tell the person.
- `HEAD` missing or not valid: the file cannot be opened.
- Size limits (10 000 pixels on a side, 64 megapixels) are checked before memory is used. A tile that unpacks to more than its size is refused without unpacking the rest.
- Layer numbers must be unique. Groups can be 64 deep.

## Rules for writing

Write everything to a temporary file next to the target, ask the system to put it on the disk, then rename it over the old file. The old file stays complete until that moment.

The same drawing always gives the same bytes.
