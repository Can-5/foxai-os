#!/usr/bin/env bash
# Secure Boot with this computer's own key: made, confirmed on shim's blue
# screen with real key presses, then an LTS kernel signed with it starts.
set -uo pipefail
export FOXAI_VM_SECUREBOOT=1
NAME=mok PORT=2355; . "$(dirname "$0")/lib.sh"
keys() { for k in "$@"; do echo "sendkey $k" | socat - UNIX-CONNECT:"$FOXAI_VM_DIR/monitor" > /dev/null; sleep 0.4; done; }
picture() { echo "screendump $FOXAI_VM_DIR/$1.ppm" | socat - UNIX-CONNECT:"$FOXAI_VM_DIR/monitor" > /dev/null; sleep 0.5; }
vm load staged; vm start; vm wait; restart
is "Secure Boot açık" "SecureBoot enabled" "$(in_vm 'mokutil --sb-state' | head -1)"
answer="$(in_vm 'foxai-update anahtar 2>&1')"
code="$(grep -oE '[0-9]{8}' <<< "$answer" | tail -1)"
is "sekiz haneli kod verildi" 8 "${#code}"
is "anahtar yalnız root ve akmods'a açık" 0 "$(in_vm 'find /etc/pki/akmods -name "*.priv" -perm /007 | wc -l')"
has "onay bekliyor" "onayınızı bekliyor" "$(in_vm 'foxai-update aygitlar' | tail -1)"
in_vm systemctl reboot; sleep 12
picture mok0; keys ret; sleep 1; picture mok1        # any key opens the menu
keys down ret; sleep 1; picture mok2                 # Enroll MOK
keys down ret; sleep 1; picture mok3                 # Continue
keys down ret; sleep 1                               # Yes
for ((i = 0; i < 8; i++)); do keys "${code:i:1}"; done; picture mok4
keys ret; sleep 1.5; picture mok5; keys ret          # Reboot
vm wait 120
has "anahtar tanındı" "tanınıyor" "$(in_vm 'foxai-update aygitlar' | tail -1)"
in_vm 'foxai-update kanal lts; foxai-update hazirla 2>&1' | tail -4 | sed 's/^/    /'
restart
has "LTS kernel Secure Boot ile açıldı" "6.18." "$(in_vm uname -r)"
is "Secure Boot hâlâ açık" "SecureBoot enabled" "$(in_vm 'mokutil --sb-state' | head -1)"
is "sistem sağlıklı" 1 "$(in_vm 'foxai-update durum' | grep -c '^\*.*sağlıklı')"
finish
