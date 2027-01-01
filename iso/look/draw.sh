#!/bin/bash
# Renders the installer's pictures into the files that build.sh packs.
set -euo pipefail
cd "$(dirname "$0")"
OUT=../installer/usr/share/anaconda/pixmaps
TMP=$(mktemp -d); trap 'rm -r -- "$TMP"' EXIT
python3 draw.py "$TMP"
for name in sidebar-bg page-bg; do
    magick -background none "$TMP/$name.svg" -strip -define png:exclude-chunks=date,time "$OUT/$name.png"
done
