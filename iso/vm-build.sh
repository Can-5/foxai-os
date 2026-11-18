#!/usr/bin/env bash
# FoxAI OS Rolling Release — ISO build script
# Kullanım: ./iso/vm-build.sh [image-size-in-MB]
set -euo pipefail

IMAGE_SIZE="${1:-14336}"
KS_FILE="iso/foxai-os-rolling-kde.ks"
RESULT_DIR="out"
ISO_NAME="FoxAI-OS-Rolling-KDE-x86_64.iso"
VOLID="FoxAI-OS-Rolling-KDE"

mkdir -p "$RESULT_DIR"

exec livemedia-creator \
    --make-iso \
    --iso-only \
    --ks="$KS_FILE" \
    --resultdir="$RESULT_DIR" \
    --iso-name="$ISO_NAME" \
    --volid="$VOLID" \
    --image-size "$IMAGE_SIZE"
