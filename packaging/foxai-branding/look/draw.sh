#!/bin/bash
# Makes the colour schemes and the pictures of the start screen in SOURCES.
set -euo pipefail
cd "$(dirname "$0")"
S=../SOURCES
TMP=$(mktemp -d); trap 'rm -r -- "$TMP"' EXIT
python3 colors.py "$S"
python3 plymouth.py "$TMP" "$S/foxai-logo.svg"
export OUT="$S/plymouth"
find "$TMP" -name '*.svg' -print0 | xargs -0 -P4 -I{} sh -c \
    'magick -background none "$1" -strip -define png:exclude-chunks=date,time "$OUT/$(basename "$1" .svg).png"' _ {}
