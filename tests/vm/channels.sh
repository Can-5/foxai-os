#!/usr/bin/env bash
# Boots a kernel from the channels that do not come from Fedora 45 itself.
#   channels.sh [mainline] [lts]
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CACHE="$HOME/.cache/foxai-os-vm"
RPM="$(ls -t "$HERE"/../../rust/target/rpm/foxai-update-*.rpm | head -1)"
RELEASE="$(ls -t "$HERE"/../../rust/target/rpm/foxai-release-*.rpm | head -1)"
vm() { "$HERE/vm.sh" "$@"; }
[ $# -gt 0 ] || set -- mainline lts
port=2330; rc=0
for c in "$@"; do
    port=$((port + 1))
    export FOXAI_VM_DIR="$CACHE/s-$c" FOXAI_VM_PORT=$port FOXAI_VM_MB=2048
    mkdir -p "$FOXAI_VM_DIR"; vm kill 2>/dev/null
    vm load staged; vm start; vm wait; vm put "$RPM" "$RELEASE"
    # The disk "staged" becomes an updated system first; only the kernel is left to fetch.
    vm ssh 'systemctl reboot'; sleep 5; vm wait
    for _ in $(seq 60); do vm ssh 'foxai-update durum' | grep -q '^\*.*sağlıklı' && break; sleep 1; done
    vm ssh "dnf5 -y remove foxai-update >/dev/null 2>&1; dnf5 -y install ./foxai-*.rpm >/dev/null 2>&1; uname -r; foxai-update kanal $c; foxai-update hazirla" || { rc=1; vm kill; continue; }
    want="$(vm ssh "foxai-update durum --json" | jq -r '.deployments[] | select(.status=="staged") | .kernel')"
    vm ssh 'systemctl reboot'; sleep 5; vm wait
    for _ in $(seq 60); do vm ssh 'foxai-update durum' | grep -q 'deniyor\|deneniyor' || break; sleep 1; done
    got="$(vm ssh uname -r)"
    vm ssh 'foxai-update durum'
    if [ -n "$want" ] && [ "$got" = "$want" ]; then echo "== $c: GEÇTİ ($got)"; else echo "== $c: KALDI (beklenen $want, çalışan $got)"; rc=1; fi
    vm ssh 'foxai-update kanal stable; foxai-update hazirla' && vm ssh "foxai-update durum --json" | jq -r '"   stable kanala dönüş hazırlandı: " + (.deployments[0].kernel)'
    vm kill
done
exit $rc
