#!/usr/bin/env bash
# Build programs for Apple silicon on Linux, where GitHub's machines start at
# once (its Macs can take a quarter of an hour, or none be free):
#
#   tools/macos/cross.sh build|test <what cargo takes>
#
# The C in the crates is compiled by Zig, which carries the C library's
# headers; the link is lld's, which comes with Rust, against a stand-in for
# Apple's SDK made here: the names of the system's libraries and nothing
# else. The symbols are looked up when the program starts, in the libraries
# it names. For Massif Preview and the tests the Mac runs; the app itself is
# built on a Mac.
set -euo pipefail
target=aarch64-apple-darwin
work=${CROSS_DIR:-${RUNNER_TEMP:-/tmp}/massif-cross}
mkdir -p "$work/sdk/usr/lib" "$work/sdk/System/Library/Frameworks"

stub() { # <file> <install name> [exports]
    mkdir -p "$(dirname "$1")"
    cat > "$1" <<EOF
--- !tapi-tbd
tbd-version:     4
targets:         [ arm64-macos ]
install-name:    '$2'
exports:
  - targets:     [ arm64-macos ]
    symbols:     [ ${3:-_massif_nothing} ]
...
EOF
}
for lib in System objc iconv c m z c++; do
    name=$lib
    case $lib in c | m) name=System ;; esac
    suffix=.dylib
    case $name in System) suffix=.B.dylib ;; iconv) suffix=.2.dylib ;; objc) suffix=.A.dylib ;; z | c++) suffix=.1.dylib ;; esac
    stub "$work/sdk/usr/lib/lib$lib.tbd" "/usr/lib/lib$name$suffix" "$([ "$name" != System ] || echo dyld_stub_binder)"
done
cat > "$work/link" <<EOF
#!/usr/bin/env bash
# The frameworks a link asks for, made on the way; then lld.
prev=""
for a in "\$@"; do
    case "\$prev" in -framework | -weak_framework | -needed_framework)
        f="$work/sdk/System/Library/Frameworks/\$a.framework/\$a.tbd"
        case "\$a" in AppKit | Foundation) v=C ;; *) v=A ;; esac
        [ -f "\$f" ] || { mkdir -p "\$(dirname "\$f")"; sed "s#'/usr/lib/libobjc.A.dylib'#'/System/Library/Frameworks/\$a.framework/Versions/\$v/\$a'#" "$work/sdk/usr/lib/libobjc.tbd" > "\$f"; } ;;
    esac
    prev=\$a
done
exec "$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin/rust-lld" "\$@" -undefined dynamic_lookup
EOF
cat > "$work/cc" <<EOF
#!/usr/bin/env bash
# Zig's compiler, told the target its own way.
args=()
skip=""
for a in "\$@"; do
    if [ -n "\$skip" ]; then skip=""; continue; fi
    case "\$a" in
    -arch | -isysroot | -target) skip=1 ;;
    --target=* | -mmacosx-version-min=* | -mmacos-version-min=*) ;;
    *) args+=("\$a") ;;
    esac
done
exec python3 -m ziglang "\$(basename "\$0")" -target aarch64-macos.11.0-none "\${args[@]}"
EOF
cp "$work/cc" "$work/c++"
printf '#!/bin/sh\nexec python3 -m ziglang ar "$@"\n' > "$work/ar"
chmod +x "$work/link" "$work/cc" "$work/c++" "$work/ar"
rustup target add "$target"
export SDKROOT="$work/sdk" MACOSX_DEPLOYMENT_TARGET=11.0
export CC_aarch64_apple_darwin="$work/cc" CXX_aarch64_apple_darwin="$work/c++" AR_aarch64_apple_darwin="$work/ar"
export CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER="$work/link"
export CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS="-Clinker-flavor=ld64.lld"
verb=$1
shift
exec cargo "$verb" --target "$target" "$@"
