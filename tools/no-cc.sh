#!/bin/sh
# In place of the C compiler and archiver where Rust is only checked, not
# linked (clippy for the Mac on GitHub's Linux, tools/checks.sh): makes the
# file it is asked for, empty.
case "${1:-}" in *[cq]*[!-]* | [cq]*) case "$1" in -*) ;; *) : > "$2"; exit 0 ;; esac ;; esac
while [ $# -gt 0 ]; do
    [ "$1" != -o ] || : > "$2"
    shift
done
