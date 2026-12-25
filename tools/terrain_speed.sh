#!/usr/bin/env bash
# What the terrain graph costs, node by node and graph by graph, one process
# each (crates/massif-terrain/examples/speed.rs says what a line holds):
#
#   tools/terrain_speed.sh <the speed program> <samples a side> [share] [of]
#
# With `share` and `of`, that part of the cases only. Two builds' lines are
# the same but for their times when they give the same terrain bit for bit.
set -euo pipefail
speed=$1
samples=$2
share=${3:-0}
of=${4:-1}
k=0
limit=$(command -v timeout || command -v gtimeout || true)
"$speed" list | while IFS= read -r case; do
    if [ $((k++ % of)) = "$share" ]; then
        ${limit:+"$limit" 1200} "$speed" run "$case" "$samples" 40 < /dev/null 2>&1 | tail -1 || echo "$case	$samples	stopped"
    fi
done
