#!/bin/bash
# Type check and lints with short messages. "./check.sh" or "./check.sh --tests".
export PATH="/d/Rust/cargo/bin:/d/Rust/dlltool:$PATH" CARGO_HOME='D:\Rust\cargo' RUSTUP_HOME='D:\Rust\rustup'
cd "$(dirname "$0")" && time cargo clippy --workspace "$@" --message-format short 2>&1 | grep -vE "^\s*(Compiling|Checking|Blocking)" | head -${LINES_MAX:-120}
