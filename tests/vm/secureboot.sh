#!/usr/bin/env bash
# Secure Boot switched on, with Microsoft's keys as on a bought computer.
# Fedora's kernel must update and start; one with a foreign key must be refused while
# it is prepared, because GRUB could not be asked to turn back from it.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export FOXAI_VM_DIR="$HOME/.cache/foxai-os-vm/s-secureboot" FOXAI_VM_PORT=2351 FOXAI_VM_MB=1536 FOXAI_VM_SECUREBOOT=1
mkdir -p "$FOXAI_VM_DIR"; FAILED=0
vm() { "$HERE/vm.sh" "$@"; }
in_vm() { vm ssh "$@"; }
is() { if [ "$2" = "$3" ]; then echo "  PASS: $1"; else echo "  FAIL: $1 (beklenen '$2', gelen '$3')"; FAILED=1; fi; }
trap 'vm kill' EXIT

vm load staged; vm start; vm wait
is "Secure Boot açık" "SecureBoot enabled" "$(in_vm 'mokutil --sb-state' | head -1)"
in_vm systemctl reboot; sleep 5; vm wait
for _ in $(seq 60); do in_vm 'foxai-update durum' | grep -q '^\*.*sağlıklı' && break; sleep 1; done
is "Fedora'nın yeni kerneli Secure Boot ile açıldı" 7.3.11-300.fc45.x86_64 "$(in_vm uname -r)"
is "kernel kilidi açık" "[integrity]" "$(in_vm "grep -o '\[.*\]' /sys/kernel/security/lockdown")"
before="$(in_vm 'grub2-editenv - list; ls /boot/foxai /boot/loader/entries')"

in_vm 'foxai-update kanal lts' >/dev/null
answer="$(in_vm 'foxai-update hazirla 2>&1'; echo "kod $?")"
echo "$answer" | tail -3 | sed 's/^/    /'
is "tanınmayan imzalı kernel reddedildi" 1 "$(grep -c 'Secure Boot açık, ama bu kernel' <<< "$answer")"
is "açılış ayarları değişmedi" "$before" "$(in_vm 'grub2-editenv - list; ls /boot/foxai /boot/loader/entries')"
[ "$FAILED" = 0 ] && echo "== Secure Boot: GEÇTİ" || echo "== Secure Boot: KALDI"; exit "$FAILED"
