#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
if [ "$(uname -s)" != Darwin ]; then
    printf '%s\n' 'The AxRime input source bundle requires macOS and an Apple SDK.' >&2
    exit 1
fi

repo_root=$(pwd)
native="$repo_root/crates/axrime-macos/native"
target_dir="$repo_root/target"
export MACOSX_DEPLOYMENT_TARGET=13.0
npm --prefix apps/settings ci
npm --prefix apps/settings run build
cargo build --release --locked -p axrime-macos -p axrime-settings --target-dir "$target_dir"

stage=$(mktemp -d "$target_dir/axrime-app.XXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/AxRime.app"
mkdir -p "$app/Contents/MacOS"
mkdir -p "$app/Contents/Resources"
cp "$native/Info.plist" "$app/Contents/Info.plist"
cp "$native/AxRimeInputSource.pdf" "$app/Contents/Resources/AxRimeInputSource.pdf"
for localization in "$native"/*.lproj; do
    ditto "$localization" "$app/Contents/Resources/$(basename "$localization")"
done
cp "$target_dir/release/axrime-settings" "$app/Contents/MacOS/axrime-settings"
ditto "$repo_root/apps/settings/dist" "$app/Contents/Resources/settings"
plutil -lint "$app/Contents/Info.plist"
xcrun clang -fobjc-arc -Wall -Wextra -Werror \
    "$native/main.m" "$native/controller.m" "$target_dir/release/libaxrime_macos.a" \
    -framework AppKit -framework Carbon -framework CoreGraphics -framework InputMethodKit \
    -framework Metal -framework QuartzCore -framework Security -liconv \
    -o "$app/Contents/MacOS/AxRime"
codesign --force --sign "${AXRIME_CODESIGN_IDENTITY:--}" "$app/Contents/MacOS/axrime-settings"
codesign --sign "${AXRIME_CODESIGN_IDENTITY:--}" "$app"
codesign --verify --strict --deep "$app"
ditto "$app" "$target_dir/AxRime.app"
printf '%s\n' "$target_dir/AxRime.app"
