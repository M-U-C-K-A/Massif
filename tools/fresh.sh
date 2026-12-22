#!/usr/bin/env bash
# Tell cargo which sources a build folder restored from a cache has compiled
# already: tools/fresh.sh <folder>, after the checkout and the cache, before
# cargo. Cargo goes by files' times, which a checkout sets anew, and would
# compile every crate of the workspace again. A file whose content is that of
# the build (<folder>/.sources, written here for the next one) gets an old
# time, any other the present one; so do folders, by what they hold.
set -euo pipefail
dir=$1
mkdir -p "$dir"
now=$(mktemp)
git -c core.quotePath=false ls-files -s | LC_ALL=C sort > "$now"
if [ -f "$dir/.sources" ]; then
    find . -type d \( -name .git -o -path "./$dir" \) -prune -o -type d -exec touch -d 2001-01-01 {} +
    git ls-files -z | xargs -0 touch -d 2001-01-01
    LC_ALL=C comm -3 "$now" "$dir/.sources" | sed 's/^\t//' | cut -f2- | sort -u | while IFS= read -r f; do
        echo "differs from the cached build: $f"
        [ ! -e "$f" ] || touch "$f"
        while f=$(dirname "$f") && [ "$f" != . ]; do [ ! -d "$f" ] || touch "$f"; done
    done
fi
mv "$now" "$dir/.sources"
