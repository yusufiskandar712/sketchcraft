#!/bin/sh
# Walks through the program in a window outside of the screen and stores pictures in a new folder in "captures".
export PATH="/d/Rust/cargo/bin:/d/Rust/dlltool:$PATH" CARGO_HOME='D:\Rust\cargo' RUSTUP_HOME='D:\Rust\rustup'
cd "$(dirname "$0")" || exit 1
to=captures/${1:-$(date +%m%d-%H%M%S)}
mkdir -p "$to"
cargo build -p sketchcraft 2>&1 | grep -E '^(error|warning)' -A6
timeout 100 target/debug/sketchcraft.exe --capture "$(cygpath -w "$PWD/$to")" 2>&1
echo "ended with $?: $to"
