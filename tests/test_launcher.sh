#!/usr/bin/env bash
# Test: FoxAI Launcher dosyaları mevcut mu?
set -euo pipefail
FAIL=0
[ -f desktop/launcher/launcher.qml ] || { echo "FAIL: launcher.qml EKSIK"; FAIL=1; }
[ -f desktop/launcher/launcher.js ] || { echo "FAIL: launcher.js EKSIK"; FAIL=1; }
[ -f desktop/launcher/metadata.desktop ] || { echo "FAIL: metadata.desktop EKSIK"; FAIL=1; }
grep -q "org.foxai.launcher" desktop/launcher/metadata.desktop 2>/dev/null || { echo "FAIL: plugin adı EKSIK"; FAIL=1; }
[ "$FAIL" -ne 0 ] && { echo "SONUC: launcher testi BASARISIZ"; exit 1; }
echo "SONUC: launcher testi BASARILI"; exit 0
