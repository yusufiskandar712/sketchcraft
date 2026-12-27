# Clean-room protocol

SketchCraft reproduces the *kinds of things* a painting program can do. It does not reproduce how any other program does them.

## Never used

- Source code of Adobe or any other proprietary program, decompiled or leaked.
- Internal documents.
- Shaders, algorithms, brushes, textures, icons, fonts or pictures taken out of another program.
- Anything that goes around a license or an access control.

## Allowed

- Public product pages, help pages and tutorials.
- What a person can see on public screenshots or while lawfully using a program.
- Published research, open standards, and libraries under a license that fits MIT.

## How it works

1. **Specification.** What a feature does for the person using it is written down in our own words in [FUNCTIONAL_SPECIFICATIONS.md](FUNCTIONAL_SPECIFICATIONS.md), with its public source in [SOURCE_PROVENANCE.md](SOURCE_PROVENANCE.md).
2. **Design.** The algorithm is chosen from general knowledge, published formulas or our own thinking, and described in the engine specs.
3. **Code and tests.** Tests check behaviour that we specified, never "looks like program X".
4. **Log.** Every step that touched reference material goes into [CLEAN_ROOM_LOG.md](CLEAN_ROOM_LOG.md).

Names, colors, layout, symbols and wording are our own. The word "Fresco" and other Adobe names are used only in documents, to say where a public fact came from.

## What this protocol is not

It is a working rule, not a legal certificate. The strongest form of clean-room work has two separate teams. Here one AI agent wrote the specification first and the code afterwards, so the separation is in time and in documents, not between people. Anybody who wants to sell SketchCraft should ask a lawyer, also about patents, which this project has not searched.
