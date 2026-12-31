#!/usr/bin/env bash
# Test: FoxAI Dynamic Island dosyaları mevcut mu?
set -euo pipefail
FAIL=0
[ -f desktop/dynamic-island/island.qml ] || { echo "FAIL: island.qml EKSIK"; FAIL=1; }
[ -f desktop/dynamic-island/island.js ] || { echo "FAIL: island.js EKSIK"; FAIL=1; }
[ -f desktop/dynamic-island/island-daemon.js ] || { echo "FAIL: island-daemon.js EKSIK"; FAIL=1; }
[ -f desktop/dynamic-island/metadata.desktop ] || { echo "FAIL: metadata.desktop EKSIK"; FAIL=1; }
grep -q "foxai-dynamic-island" desktop/dynamic-island/metadata.desktop 2>/dev/null || { echo "FAIL: plugin adı EKSIK"; FAIL=1; }
[ "$FAIL" -ne 0 ] && { echo "SONUC: dynamic island testi BASARISIZ"; exit 1; }
echo "SONUC: dynamic island testi BASARILI"; exit 0
