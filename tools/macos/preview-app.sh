#!/bin/sh
# Make Massif Preview of the two programs in a folder and put it beside
# Massif, never in its place:
#
#   tools/macos/preview-app.sh <folder of massif and massif-cli> <what it holds> [<applications folder>]
#
# It has its own name and identifier, opens no file type by itself, and is
# signed ad hoc here. The program itself keeps its settings, automatic saves
# and caches in folders of its own (crates/massif-app/src/preview.rs).
set -eu
cd "$(dirname "$0")/../.."
built=$1 holds=$2 dest=${3:-/Applications}
# Only a program built as a preview: any other would use Massif's own folders.
grep -aq "massif-preview" "$built/massif" || { echo "$built/massif was not built as a preview (MASSIF_PREVIEW): not installed." >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/Massif Preview.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$built/massif" "$app/Contents/MacOS/massif-preview"
cp "$built/massif-cli" "$app/Contents/MacOS/massif-cli"
chmod +x "$app/Contents/MacOS/"*
cp crates/massif-app/assets/icon.icns "$app/Contents/Resources/Massif.icns"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
plist="$app/Contents/Info.plist"
put() { plutil -insert "$1" "$2" "$3" "$plist"; }
plutil -create xml1 "$plist"
put CFBundleName -string "Massif Preview"
put CFBundleDisplayName -string "Massif Preview"
put CFBundleIdentifier -string io.github.m-u-c-k-a.massif-preview
put CFBundleExecutable -string massif-preview
put CFBundleIconFile -string Massif
put CFBundlePackageType -string APPL
put CFBundleShortVersionString -string "$version"
put CFBundleVersion -string "$version"
put CFBundleGetInfoString -string "$holds, not checked"
put LSMinimumSystemVersion -string 11.0
put NSHighResolutionCapable -bool true
codesign --force --sign - "$app/Contents/MacOS/massif-cli"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
mkdir -p "$dest"
rm -rf "$dest/Massif Preview.app"
ditto "$app" "$dest/Massif Preview.app"
