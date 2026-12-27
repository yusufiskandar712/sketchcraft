#!/bin/sh
# Writes docs/DEPENDENCY_LICENSES.md from the libraries that are really built for Windows.
[ -d /d/Rust ] && export PATH="/d/Rust/cargo/bin:/d/Rust/dlltool:$PATH" CARGO_HOME='D:\Rust\cargo' RUSTUP_HOME='D:\Rust\rustup'
cd "$(dirname "$0")" || exit 1
registry=$(cygpath "${CARGO_HOME:-$USERPROFILE/.cargo}")/registry
cargo tree --offline -p sketchcraft -e normal,build --prefix none --format '{p}|{l}|{r}' | sed 's/ (\*)$//; s/ (proc-macro)//' | grep -v '^sketchcraft' | sort -u |
awk -F'|' 'BEGIN {
    print "# Licenses of the libraries\n"
    print "Made by `licenses.sh` from `cargo tree` for Windows. SketchCraft itself: MIT, see [LICENSE](../LICENSE).\n"
    print "Every library offers a permissive license. Where the GPL is named, it is one of two choices, and we take the other one. The fonts in `epaint_default_fonts` (OFL and Ubuntu font license) are part of the program as a fallback.\n"
    print "| Library | License | Source |\n| --- | --- | --- |"
} { sub(/ v/, " ", $1); print "| " $1 " | " ($2 == "" ? "**not stated**" : $2) " | " $3 " |" }' > docs/DEPENDENCY_LICENSES.md

# Writes target/release/LICENSES.txt, which the installer puts next to the program: all license texts, equal ones once.
{
    cat LICENSE
    printf '\n\nSketchCraft contains the libraries below. Where a library offers a choice, SketchCraft uses it under the Apache License 2.0 or the MIT license.\n'
    printf 'Some libraries bring no text of their own. For them the text of the Apache License 2.0 in this file counts; clipboard-win has the Boost license.\nThe standard library of Rust is included too, under the same two licenses: https://www.rust-lang.org\n\n'
    sed -n 's/^| \([^|]*[0-9]\) | \([^|]*\) | \([^|]*\) |$/\1: \2, \3/p' docs/DEPENDENCY_LICENSES.md
    sed -n 's/^| \([^ |]*\) \([0-9][^ |]*\) |.*/\1-\2/p' docs/DEPENDENCY_LICENSES.md | while read -r library; do
        find "$registry"/src/*/"$library" -maxdepth 2 -type f \( -iname 'licen[sc]e*' -o -iname 'copying*' -o -iname 'copyright*' -o -iname 'notice*' -o -path '*/fonts/*.txt' \)
    done | xargs -d '\n' md5sum | sort | awk '
        function text() { if (path) { print "\n\n" line "\n" names line "\n"; while ((getline l < path) > 0) { sub(/\r$/, "", l); print l } close(path) } }
        BEGIN { line = "================================================================================" }
        $1 != last { text(); names = ""; last = $1 }
        { path = substr($0, 35); short = path; sub(/.*\/src\/[^\/]*\//, "", short); names = names short "\n" }
        END { text() }'
} >target/release/LICENSES.txt
