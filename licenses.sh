#!/bin/sh
# Writes docs/DEPENDENCY_LICENSES.md from the libraries that are really built for Windows.
export PATH="/d/Rust/cargo/bin:/d/Rust/dlltool:$PATH" CARGO_HOME='D:\Rust\cargo' RUSTUP_HOME='D:\Rust\rustup'
cd "$(dirname "$0")" || exit 1
cargo tree --offline -p drawcraft -e normal,build --prefix none --format '{p}|{l}|{r}' | sed 's/ (\*)$//; s/ (proc-macro)//' | grep -v '^drawcraft' | sort -u |
awk -F'|' 'BEGIN {
    print "# Licenses of the libraries\n"
    print "Made by `licenses.sh` from `cargo tree` for Windows. DrawCraft itself: MIT, see [LICENSE](../LICENSE).\n"
    print "Every library offers a permissive license. Where the GPL is named, it is one of two choices, and we take the other one. The fonts in `epaint_default_fonts` (OFL and Ubuntu font license) are part of the program as a fallback.\n"
    print "| Library | License | Source |\n| --- | --- | --- |"
} { sub(/ v/, " ", $1); print "| " $1 " | " ($2 == "" ? "**not stated**" : $2) " | " $3 " |" }' > docs/DEPENDENCY_LICENSES.md
