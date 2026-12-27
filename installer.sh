#!/bin/sh
# Builds the release program and packs it into dist/SketchCraft-<version>-setup.exe.
export PATH="/d/Rust/cargo/bin:/d/Rust/dlltool:$PATH" CARGO_HOME='D:\Rust\cargo' RUSTUP_HOME='D:\Rust\rustup'
cd "$(dirname "$0")" || exit 1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release -p sketchcraft && ./licenses.sh &&
    MSYS2_ARG_CONV_EXCL='*' /d/Rust/InnoSetup/ISCC.exe /Q "/DVersion=$version" installer.iss && ls -la dist
