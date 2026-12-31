#!/usr/bin/env bash
# The recovery menu without a desktop, driven over the serial console, and the
# rule that cleaning never removes the system that starts next.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export FOXAI_VM_DIR="$HOME/.cache/foxai-os-vm/s-recovery" FOXAI_VM_PORT=2350 FOXAI_VM_MB=1536 FOXAI_VM_CONSOLE=1
mkdir -p "$FOXAI_VM_DIR"; FAILED=0
vm() { "$HERE/vm.sh" "$@"; }
in_vm() { vm ssh "$@"; }
is() { if [ "$2" = "$3" ]; then echo "  PASS: $1"; else echo "  FAIL: $1 (beklenen '$2', gelen '$3')"; FAILED=1; fi; }
type_line() { printf '%s\n' "$1" | socat - "UNIX-CONNECT:$FOXAI_VM_DIR/console"; }
screen() { tr -d '\r' < "$FOXAI_VM_DIR/serial.log" | sed 's/\x1b\[[0-9;?]*[A-Za-z]//g'; }
await() { for _ in $(seq "${2:-60}"); do screen | grep -qF "$1" && return 0; sleep 1; done; return 1; }
trap 'vm kill' EXIT

vm load staged; vm start; vm wait
in_vm systemctl reboot; sleep 5; vm wait
for _ in $(seq 60); do in_vm 'foxai-update durum' | grep -q '^\*.*sağlıklı' && break; sleep 1; done
OLD="$(in_vm 'foxai-update durum --json' | jq -r '.deployments[1].id')"
NEW="$(in_vm 'foxai-update durum --json' | jq -r '.deployments[0].id')"
is "kurtarma girdisi eski sistemi açıyor" 1 "$(in_vm "grep -c 'linux.*$OLD' /boot/loader/entries/0-foxai-recovery.conf")"

in_vm "foxai-update geri-al $OLD; foxai-update temizle" >/dev/null
is "seçilen eski sistem temizlikte korundu" yes "$(in_vm "test -f /boot/foxai/$OLD/vmlinuz && echo yes")"
in_vm "foxai-update geri-al $NEW" >/dev/null

in_vm 'grub2-editenv - set next_entry=0-foxai-recovery; systemctl reboot'
if await "Seçiminiz:" 90; then echo "  PASS: menü masaüstü olmadan açıldı"; else echo "  FAIL: menü açılmadı"; screen | tail -20; exit 1; fi
screen | sed -n '/FoxAI OS kurtarma/,$p' | head -14 | sed 's/^/    /'
is "ağ ve SSH kapalı, yalnızca menü var" no "$(timeout 5 "$HERE/vm.sh" ssh true 2>/dev/null && echo yes || echo no)"
type_line 9; await "Böyle bir seçenek yok: 9" 10; is "yanlış seçim reddedildi" 0 $?
type_line ""; sleep 1; type_line 2; await "Bundan sonra kernel 7.2.11" 15; is "eski sistem seçildi" 0 $?
type_line ""; sleep 1; type_line y; sleep 6; vm wait
is "eski sistem açıldı" 7.2.11-300.fc45.x86_64 "$(in_vm uname -r)"
is "sonraki açılışlarda da o" "foxai-$OLD" "$(in_vm 'grub2-editenv - list' | sed -n 's/^saved_entry=//p')"
[ "$FAILED" = 0 ] && echo "== kurtarma: GEÇTİ" || echo "== kurtarma: KALDI"; exit "$FAILED"
