#!/usr/bin/env bash
# Builds the packages and runs every VM test. Results: ~/.cache/foxai-os-vm/all.txt
set -uo pipefail
# Settings for a VM used by hand must not redirect the tests.
unset "${!FOXAI_VM_@}"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OUT="$HOME/.cache/foxai-os-vm/all.txt"; : > "$OUT"
step() { echo "### $*" >> "$OUT"; "$@" >> "$OUT" 2>&1; echo "### sonuç $?" >> "$OUT"; }
if [ -z "${FOXAI_TESTS:-}" ]; then # a chosen few use the disks at hand
    step "$HERE/../../packaging/foxai-update/build.sh"
    step "$HERE/scenarios.sh" prepare
fi
# One VM at a time: several together once filled the memory and froze the
# computer. Before each test, up to ten minutes for memory to become free.
room() {
    for _ in $(seq 60); do
        [ "$(awk '/^MemAvailable/ {print int($2 / 1024)}' /proc/meminfo)" -ge "${FOXAI_FREE_MB:-3500}" ] && return
        sleep 10
    done
    echo "FAIL: boş bellek yetersiz"; return 1
}
for t in ${FOXAI_TESTS:-scenarios driver service history recovery secureboot mok devices sources}; do
    { room && "$HERE/$t.sh"; echo "### sonuç $?"; } > "$OUT.$t" 2>&1
done
cat "$OUT".{scenarios,service,history,recovery,secureboot,mok,devices,driver,sources} >> "$OUT"
step "$HERE/channels.sh" "${@:-mainline}"
grep -E '^== |^### sonuç|FAIL' "$OUT"
