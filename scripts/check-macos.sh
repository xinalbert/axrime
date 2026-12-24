#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
sh scripts/build-macos.sh
codesign --verify --strict --deep target/AxRime.app

native=crates/axrime-macos/native
export MACOSX_DEPLOYMENT_TARGET=13.0
xcrun clang -fobjc-arc -Wall -Wextra -Werror \
    -DIsSecureEventInputEnabled=AxrimeSmokeSecureEventInputEnabled \
    "$native/smoke.m" "$native/controller.m" target/release/libaxrime_macos.a \
    -framework AppKit -framework Carbon -framework CoreGraphics -framework InputMethodKit \
    -framework CoreText -framework QuartzCore -framework Security -liconv \
    -o target/axrime-macos-smoke
test_config=$(mktemp -d "${TMPDIR:-/tmp}/axrime-smoke.XXXXXX")
trap 'rm -rf "$test_config"' EXIT
printf '%s\n' 'version: 1' 'input:' '  candidate_count: 2' '  learn_from_selection: false' > "$test_config/settings.yaml"
cp target/AxRime.app/Contents/Resources/dictionaries/japanese/japanese.dict.yaml "$test_config/"
AXRIME_CONFIG_FILE="$test_config/settings.yaml" \
    target/axrime-macos-smoke target/AxRime.app/Contents/Resources/AxRimeInputSource.pdf "$test_config/settings.yaml"
