#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
sh scripts/build-macos.sh

native=crates/axrime-macos/native
export MACOSX_DEPLOYMENT_TARGET=13.0
xcrun clang -fobjc-arc -Wall -Wextra -Werror \
    "$native/smoke.m" "$native/controller.m" target/release/libaxrime_macos.a \
    -framework AppKit -framework Carbon -framework CoreGraphics -framework InputMethodKit \
    -framework Metal -framework QuartzCore -framework Security -liconv \
    -o target/axrime-macos-smoke
target/axrime-macos-smoke target/AxRime.app/Contents/Resources/AxRimeInputSource.pdf
