#!/usr/bin/env bash
# Test: foxai-release identity — /etc/os-release must report FoxAI OS 45
set -euo pipefail

FAIL=0

check() {
    local key="$1" expected="$2"
    local actual
    actual=$(grep -E "^${key}=" /etc/os-release 2>/dev/null | cut -d= -f2- | tr -d '"' || true)
    if [ "$actual" = "$expected" ]; then
        echo "PASS: ${key}=${expected}"
    else
        echo "FAIL: ${key}=${actual} (expected ${expected})"
        FAIL=1
    fi
}

check NAME "FoxAI OS"
check VERSION "45"
check ID "foxai"
check ID_LIKE "fedora"
check VERSION_ID "45"
check PRETTY_NAME "FoxAI OS 45"

if [ "$FAIL" -ne 0 ]; then
    echo "SONUC: foxai-release kimlik testi BASARISIZ"
    exit 1
fi
echo "SONUC: foxai-release kimlik testi BASARILI"
exit 0
