#!/usr/bin/env bash
# FoxAI OS Rolling Release — ISO build script (lorax + livemedia-creator)
# Kullanım: ./iso/vm-build.sh [image-size-align-in-MB]
# Adım 1: lorax ile boot.iso (Anaconda installer medya) oluştur
# Adım 2: livemedia-creator --no-virt ile canlı ISO oluştur (QEMU yok)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IMAGE_SIZE="${1:-14336}"
RESULT_DIR="$SCRIPT_DIR/out"
BOOT_ISO="$RESULT_DIR/images/boot.iso"
ISO_NAME="FoxAI-OS-45-KDE-x86_64.iso"
VOLID="FoxAI-OS-Rolling-KDE"
REPO_URL="https://dl.fedoraproject.org/pub/fedora/linux/releases/45/Everything/x86_64/os/"
KS_FILE="$SCRIPT_DIR/foxai-os-rolling-kde.ks"

# Yerel foxai-release RPM deposu (varsa)
LOCAL_REPO_DIR="$SCRIPT_DIR/../packaging/foxai-release/rpms"

# Önceki denemeden kalan sonuç dizinini temizle
rm -rf "$RESULT_DIR"
mkdir -p "$RESULT_DIR"

# Geçici dizinler
TMP_DIR="/tmp/lorax-tmp-$$"
CACHE_DIR="/tmp/lorax-cache-$$"
mkdir -p "$TMP_DIR" "$CACHE_DIR"

cleanup() {
    rm -rf "$TMP_DIR" "$CACHE_DIR"
}
trap cleanup EXIT

echo "=== FoxAI OS ISO build başlatılıyor (lorax + livemedia-creator) ==="
echo "Ürün: FoxAI OS 45"
echo "Mimari: x86_64"
echo "Varyant: live (KDE Plasma)"
echo "Çıktı: $RESULT_DIR/$ISO_NAME"
echo "Vol ID: $VOLID"
echo "Depo: $REPO_URL"
echo ""

# --- Adım 1: lorax ile boot.iso oluştur ---
echo "--- Adım 1/2: lorax ile boot.iso oluşturuluyor ---"

LORAX_ARGS=(
    -p "FoxAI OS"
    -v 45
    -r 1
    -s "$REPO_URL"
    --volid "$VOLID"
    --buildarch x86_64
    --tmp "$TMP_DIR"
    --cachedir "$CACHE_DIR"
    --force
)

# Yerel repo varsa ekle (foxai-release RPM için)
if [ -d "$LOCAL_REPO_DIR" ]; then
    LORAX_ARGS+=("$LOCAL_REPO_DIR")
fi

lorax "${LORAX_ARGS[@]}" "$RESULT_DIR"

if [ ! -f "$BOOT_ISO" ]; then
    echo "HATA: boot.iso bulunamadı: $BOOT_ISO"
    exit 1
fi
echo "Tamam: boot.iso oluşturuldu"

# --- Adım 2: livemedia-creator ile canlı ISO oluştur ---
echo "--- Adım 2/2: livemedia-creator ile canlı ISO oluşturuluyor ---"

livemedia-creator --make-iso \
    --iso="$BOOT_ISO" \
    --ks="$KS_FILE" \
    --no-virt \
    --iso-only \
    --resultdir="$RESULT_DIR/live" \
    --volid="$VOLID" \
    --project="FoxAI OS" \
    --releasever=45 \
    --iso-name="$ISO_NAME"

if [ ! -f "$RESULT_DIR/$ISO_NAME" ]; then
    echo "HATA: Canlı ISO bulunamadı: $RESULT_DIR/$ISO_NAME"
    exit 1
fi

echo ""
echo "=== ISO build tamamlandı: $RESULT_DIR/$ISO_NAME ==="
ls -lh "$RESULT_DIR/$ISO_NAME"
