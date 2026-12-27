#!/bin/sh
# Builds all tests, then runs the test programs at the same time. Pass a package to test only that one.
export PATH="/d/Rust/cargo/bin:/d/Rust/dlltool:$PATH" CARGO_HOME="D:\\Rust\\cargo" RUSTUP_HOME="D:\\Rust\\rustup"
cd "$(dirname "$0")" || exit 1
log=target/log
mkdir -p $log
cargo test ${1:+-p $1} --no-run --message-format=json 2>$log/build.txt >$log/build.json || { grep -E '^(error|warning)' -A6 $log/build.txt; exit 1; }
grep -E '^warning' -A6 $log/build.txt
pids=
for exe in $(grep -v '"kind":\["example"\]' $log/build.json | grep -o '"executable":"[^"]*"' | cut -d'"' -f4 | sed 's/\\\\/\//g'); do
    name=$(basename "$exe" .exe | sed 's/-[0-9a-f]*$//')
    case $exe in *sketchcraft_core*|*sketchcraft-core*) dir=crates/core ;; *) dir=crates/app ;; esac
    (cd $dir && CARGO_MANIFEST_DIR=$(pwd -W 2>/dev/null || pwd) timeout 150 "$exe" --test-threads 2 >../../$log/$name.txt 2>&1; echo $? >../../$log/$name.code) &
    names="$names $name"
done
wait
bad=0
for n in $names; do
    if [ "$(cat $log/$n.code)" = 0 ]; then grep '^test result' $log/$n.txt | sed "s/^/$n: /"; else bad=1; echo "$n: FAILED"; grep -A12 "panicked at\|^test result" $log/$n.txt | head -60; fi
done
exit $bad
