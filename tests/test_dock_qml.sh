#!/usr/bin/env bash
# Test: FoxAI Dock KWin QML script dosyaları mevcut ve geçerli mi?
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

check_file desktop/dock/dock.qml
check_file desktop/dock/dock.js
check_file desktop/dock/metadata.desktop

if grep -q "X-KDE-PluginInfo-Name=foxai-dock" desktop/dock/metadata.desktop 2>/dev/null; then
    echo "PASS: metadata.desktop foxai-dock plugin adı içeriyor"
else
    echo "FAIL: metadata.desktop foxai-dock plugin adı EKSIK"
    FAIL=1
fi

if [ "$FAIL" -ne 0 ]; then
    echo "SONUC: dock qml testi BASARISIZ"
    exit 1
fi
echo "SONUC: dock qml testi BASARILI"
exit 0
