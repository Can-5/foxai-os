#!/usr/bin/env bash
# FoxAI OS Rolling Release — ISO build script
# Kullanım: ./iso/vm-build.sh [image-size-align-in-MB]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IMAGE_SIZE="${1:-14336}"
KS_FILE="$SCRIPT_DIR/foxai-os-rolling-kde.ks"
RESULT_DIR="$SCRIPT_DIR/out"
ISO_NAME="FoxAI-OS-Rolling-KDE-x86_64.iso"
VOLID="FoxAI-OS-Rolling-KDE"

# Önceki denemeden kalan sonuç dizinini temizle (livemedia-creator kendi oluşturur)
rm -rf "$RESULT_DIR"

exec livemedia-creator \
    --make-iso \
    --iso-only \
    --ks="$KS_FILE" \
    --resultdir="$RESULT_DIR" \
    --iso-name="$ISO_NAME" \
    --volid="$VOLID" \
    --releasever 45 \
    --iso /tmp/opencode/Fedora-Server-dvd-x86_64-45-1.4.iso \
    -b "https://dl.fedoraproject.org/pub/fedora/linux/releases/45/Everything/x86_64/os/" \
    --image-size-align "$IMAGE_SIZE"