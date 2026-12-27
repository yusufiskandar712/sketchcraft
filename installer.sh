#!/bin/sh
# Builds the release program and packs it into dist/SketchCraft-<version>-setup.exe.
[ -d /d/Rust ] && export PATH="/d/Rust/cargo/bin:/d/Rust/dlltool:$PATH" CARGO_HOME='D:\Rust\cargo' RUSTUP_HOME='D:\Rust\rustup'
cd "$(dirname "$0")" || exit 1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
iscc=$(ls -d /d/Rust/InnoSetup/ISCC.exe "/c/Program Files"*/"Inno Setup"*/ISCC.exe 2>/dev/null | tail -1)
cargo build --release -p sketchcraft && ./licenses.sh &&
    MSYS2_ARG_CONV_EXCL='*' "$iscc" /Q "/DVersion=$version" installer.iss && ls -la dist
