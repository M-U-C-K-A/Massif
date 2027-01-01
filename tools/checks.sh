#!/bin/sh
# The checks a change passes before it lands: clippy and every test, whole or
# in the parts GitHub (.github/workflows/checks.yml) and the Mac share.
#
#   tools/checks.sh all              everything, built and run here
#   tools/checks.sh lint             clippy, as on the Mac wherever it runs
#   tools/checks.sh build <folder>   every test program, and the documentation's
#                                    examples, which run at once
#   tools/checks.sh build-mac <folder>
#                                    the test programs of the crates that
#                                    tools/mac-tests.txt names, for Apple silicon
#   tools/checks.sh run <folder> <k> <n>, tools/checks.sh mac <folder>
#                                    a share of the tests, and the Mac's: see
#                                    tools/tests.py
#
# On the Mac, `all` goes through tools/task.sh (land --local does), which
# keeps the machine's build slots.
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
json="--no-run --message-format=json-render-diagnostics"

lint() {
    if [ "$(uname -s)" = Darwin ]; then
        cargo clippy --workspace --all-targets -q -- -D warnings
    else
        rustup target add aarch64-apple-darwin
        cc="$PWD/tools/no-cc.sh"
        CC_aarch64_apple_darwin=$cc CXX_aarch64_apple_darwin=$cc AR_aarch64_apple_darwin=$cc SDKROOT=/ \
            cargo clippy --workspace --all-targets --target aarch64-apple-darwin -- -D warnings
    fi
}

case "${1:-}" in
all)
    lint
    cargo test --workspace -q
    ;;
lint) lint ;;
build)
    # shellcheck disable=SC2086
    cargo test --config tools/test-build.toml --workspace $json > "$2.json"
    python3 tools/tests.py pack "$2" < "$2.json"
    cargo test --config tools/test-build.toml --workspace -q --doc
    ;;
build-mac)
    set -- "$2" $(sed 's/#.*//' tools/mac-tests.txt | awk 'NF && !seen[$1]++ { print "-p", $1 }')
    folder=$1
    shift
    # shellcheck disable=SC2086
    tools/macos/cross.sh test "$@" $json > "$folder.json"
    python3 tools/tests.py pack "$folder" < "$folder.json"
    ;;
run | mac)
    what=$1
    shift
    exec python3 tools/tests.py "$what" "$@"
    ;;
*)
    sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'
    exit 1
    ;;
esac
