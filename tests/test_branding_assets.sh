#!/usr/bin/env bash
# Test: FoxAI branding varlıkları mevcut mu?
set -euo pipefail

FAIL=0

check_file() {
    if [ -f "$1" ]; then
        echo "PASS: $1 mevcut"
    else
        echo "FAIL: $1 EKSIK"
        FAIL=1
    fi
}

check_file wallpapers/foxai-default.svg
check_file wallpapers/foxai-dark.svg
check_file branding/foxai-icon-theme/index.theme
check_file branding/foxai-boot-theme/foxai.plymouth

if [ "$FAIL" -ne 0 ]; then
    echo "SONUC: branding varlık testi BASARISIZ"
    exit 1
fi
echo "SONUC: branding varlık testi BASARILI"
exit 0
