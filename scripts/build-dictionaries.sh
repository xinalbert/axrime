#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
output_dir=$1
cargo_target_dir=$2
source_dir=${AXRIME_BUNDLED_DICTIONARIES:-"$PWD/assets/dictionaries"}

mkdir -p "$(dirname "$output_dir")"
stage=$(mktemp -d "$(dirname "$output_dir")/axrime-dictionaries.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/dictionaries"
prepared="$stage/dictionaries"
cargo run --release --locked -p axrime-cli --target-dir "$cargo_target_dir" -- dictionary compile \
    "$source_dir/pinyin.dict.yaml" "$prepared/pinyin.axdict"
cp "$source_dir/english.dict.yaml" "$prepared/"
if [ -d "$source_dir/en_dicts" ]; then
    cp -R "$source_dir/en_dicts" "$prepared/"
fi
if [ -f "$source_dir/german.dict.yaml" ]; then
    cp "$source_dir/german.dict.yaml" "$prepared/"
fi
if [ -n "${AXRIME_BUNDLED_DICTIONARIES:-}" ]; then
    cp "$source_dir/Dictionary-NOTICES.txt" "$prepared/"
else
    cp "$source_dir/emoji.tsv" "$source_dir/README.md" "$source_dir/sources.tsv" "$source_dir/Rime-Ice-Credits.md" \
        "$source_dir"/LICENSE-*.txt "$prepared/"
fi

if [ -e "$output_dir" ] || [ -L "$output_dir" ]; then
    mv "$output_dir" "$stage/previous"
fi
if ! mv "$prepared" "$output_dir"; then
    if [ -e "$stage/previous" ] || [ -L "$stage/previous" ]; then
        if ! mv "$stage/previous" "$output_dir"; then
            trap - EXIT
            printf 'Previous dictionaries preserved at %s\n' "$stage/previous" >&2
        fi
    fi
    exit 1
fi
