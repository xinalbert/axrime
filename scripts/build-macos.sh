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
cp "$repo_root/assets/icons/AxRime.icns" "$app/Contents/Resources/AxRime.icns"
cp "$native/AxRimeInputSource.pdf" "$app/Contents/Resources/AxRimeInputSource.pdf"
cp "$repo_root/LICENSE" "$app/Contents/Resources/AxRime-LICENSE.txt"
cp "$repo_root/crates/axrime-egui/twemoji/NOTICE.txt" "$app/Contents/Resources/Twemoji-NOTICE.txt"
cp "$repo_root/crates/axrime-egui/twemoji/LICENSE-GRAPHICS" "$app/Contents/Resources/Twemoji-LICENSE.txt"
for localization in "$native"/*.lproj; do
    ditto "$localization" "$app/Contents/Resources/$(basename "$localization")"
done
cp "$target_dir/release/axrime-settings" "$app/Contents/MacOS/axrime-settings"
ditto "$repo_root/apps/settings/dist" "$app/Contents/Resources/settings"
if [ -n "${AXRIME_BUNDLED_DICTIONARIES:-}" ]; then
    dictionaries="$app/Contents/Resources/dictionaries"
    mkdir "$dictionaries"
    cargo run --release --locked -p axrime-cli --target-dir "$target_dir" -- dictionary compile \
        "$AXRIME_BUNDLED_DICTIONARIES/pinyin.dict.yaml" "$dictionaries/pinyin.axdict"
    cp "$AXRIME_BUNDLED_DICTIONARIES/english.dict.yaml" \
        "$AXRIME_BUNDLED_DICTIONARIES/Dictionary-NOTICES.txt" "$dictionaries/"
    if [ -f "$AXRIME_BUNDLED_DICTIONARIES/german.dict.yaml" ]; then
        cp "$AXRIME_BUNDLED_DICTIONARIES/german.dict.yaml" "$dictionaries/"
    fi
fi
plutil -lint "$app/Contents/Info.plist"
xcrun clang -fobjc-arc -Wall -Wextra -Werror \
    "$native/main.m" "$native/controller.m" "$target_dir/release/libaxrime_macos.a" \
    -framework AppKit -framework Carbon -framework CoreGraphics -framework InputMethodKit \
    -framework CoreText -framework QuartzCore -framework Security -liconv \
    -o "$app/Contents/MacOS/AxRime"
codesign --force --sign "${AXRIME_CODESIGN_IDENTITY:--}" "$app/Contents/MacOS/axrime-settings"
codesign --sign "${AXRIME_CODESIGN_IDENTITY:--}" "$app"
codesign --verify --strict --deep "$app"

output_app="$target_dir/AxRime.app"
previous_app="$stage/previous.app"
# Replace the bundle as a unit so obsolete resources cannot invalidate its signature.
if [ -e "$output_app" ] || [ -L "$output_app" ]; then
    mv "$output_app" "$previous_app"
fi
if ! mv "$app" "$output_app"; then
    if [ -e "$previous_app" ] || [ -L "$previous_app" ]; then
        if ! mv "$previous_app" "$output_app"; then
            trap - EXIT
            printf 'Previous bundle preserved at %s\n' "$previous_app" >&2
        fi
    fi
    exit 1
fi
printf '%s\n' "$output_app"
