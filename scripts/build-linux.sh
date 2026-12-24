#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
if [ "$(uname -s)" != Linux ]; then
    printf '%s\n' 'AxRime IBus and Fcitx 5 frontends require a Linux build environment.' >&2
    exit 1
fi

case "${1:-all}" in
    all) ibus=ON; fcitx=ON ;;
    ibus) ibus=ON; fcitx=OFF ;;
    fcitx5) ibus=OFF; fcitx=ON ;;
    *) printf '%s\n' 'Usage: sh scripts/build-linux.sh [all|ibus|fcitx5] [CMake options]' >&2; exit 2 ;;
esac
if [ "$#" -gt 0 ]; then shift; fi

root=$(pwd)
target="$root/target"
build="$target/linux-$ibus-$fcitx"
npm --prefix apps/settings ci
npm --prefix apps/settings run build
cargo build --release --locked -p axrime-linux -p axrime-settings --target-dir "$target/linux-rust"
sh scripts/build-dictionaries.sh "$build/dictionaries" "$target/linux-rust"
cmake -S crates/axrime-linux/native -B "$build" \
    -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr \
    -DAXRIME_RUST_LIBRARY="$target/linux-rust/release/libaxrime_linux.a" \
    -DAXRIME_SETTINGS_BINARY="$target/linux-rust/release/axrime-settings" \
    -DAXRIME_SETTINGS_ASSETS="$root/apps/settings/dist" \
    -DAXRIME_DICTIONARY_ASSETS="$build/dictionaries" \
    -DAXRIME_BUILD_IBUS="$ibus" -DAXRIME_BUILD_FCITX5="$fcitx" "$@"
cmake --build "$build" --parallel
printf '\n%s\n' "$build"
