#!/usr/bin/env bash
# Test: FoxAI OS 45 KDE ISO build çıktısı doğrulanmalı
set -euo pipefail

FAIL=0

ISO_PATH="iso/FoxAI-OS-45-KDE-x86_64.iso"

if [ -f "$ISO_PATH" ]; then
    echo "PASS: $ISO_PATH mevcut"
else
    echo "FAIL: $ISO_PATH EKSIK (ISO henüz build edilmedi)"
    FAIL=1
fi

# volid kontrolü (livemedia-creator --volid ile ayarlanır)
if command -v volname >/dev/null 2>&1 && [ -f "$ISO_PATH" ]; then
    VOLID=$(volname "$ISO_PATH" 2>/dev/null || true)
    if [ "$VOLID" = "FoxAI-OS-Rolling-KDE" ]; then
        echo "PASS: volid=FoxAI-OS-Rolling-KDE"
    else
        echo "FAIL: volid=$VOLID (expected FoxAI-OS-Rolling-KDE)"
        FAIL=1
    fi
else
    echo "SKIP: volname yok veya ISO mevcut değil"
fi

if [ "$FAIL" -ne 0 ]; then
    echo "SONUC: ISO build testi BASARISIZ"
    exit 1
fi
echo "SONUC: ISO build testi BASARILI"
exit 0
