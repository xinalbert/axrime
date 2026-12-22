#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
icons=assets/icons
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

sips -s format png "$icons/axrime.svg" --out "$stage/source.png" >/dev/null
for size in 16 24 32 48 64 128 256 512 1024; do
    magick "$stage/source.png" -filter Lanczos -resize "${size}x${size}" \
        -strip "PNG32:$stage/$size.png"
done

iconset="$stage/AxRime.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    cp "$stage/$size.png" "$iconset/icon_${size}x${size}.png"
    cp "$stage/$((size * 2)).png" "$iconset/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$iconset" -o "$stage/AxRime.icns"
magick "$stage/16.png" "$stage/24.png" "$stage/32.png" "$stage/48.png" \
    "$stage/64.png" "$stage/128.png" "$stage/256.png" "$stage/axrime.ico"

cp "$stage/256.png" "$icons/axrime.png"
cp "$stage/AxRime.icns" "$icons/AxRime.icns"
cp "$stage/axrime.ico" "$icons/axrime.ico"
