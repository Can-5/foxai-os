#!/usr/bin/env bash
# "surucu nvidia" and back. The card is made up, so this proves the way the
# driver comes and goes, not a picture on a screen.
set -uo pipefail
NAME=driver PORT=2354 MB=3072; . "$(dirname "$0")/lib.sh"; export FOXAI_VM_CPUS=6
vm load staged; vm start; vm wait
has "kart yokken reddedildi" "NVIDIA ekran kartı yok" "$(in_vm 'foxai-update surucu nvidia 2>&1')"
is "hazır güncelleme duruyor" 1 "$(staged)"
restart
fake 0000:77:00.0 030000 10de 1050; fake_on
has "eski kart reddedildi" "bu kartı desteklemiyor" "$(in_vm 'foxai-update surucu nvidia 2>&1')"
fake 0000:77:00.0 030000 10de 2520
has "RTX 3060 tanındı" "3060" "$(in_vm 'foxai-update aygitlar')"
before="$(in_vm 'rpm -qa | sort | sha256sum')"
# About a gigabyte; kept on the host for the next run.
CACHED="$HOME/.cache/foxai-os-vm/dnf-nvidia.tar"
[ ! -f "$CACHED" ] || in_vm 'tar -C /var/cache -xf -' < "$CACHED"
in_vm 'foxai-update surucu nvidia 2>&1' | tail -5 | sed 's/^/    /'
[ -f "$CACHED" ] || { in_vm 'tar -C /var/cache -cf - libdnf5' > "$CACHED.new" && mv "$CACHED.new" "$CACHED"; }
is "çalışan sistem değişmedi" "$before" "$(in_vm 'rpm -qa | sort | sha256sum')"
is "sürücü değişikliği hazır" nvidia "$(in_vm 'foxai-update durum --json' | jq -r '[.deployments[] | select(.status=="staged")][0].wish')"
restart
is "sistem sağlıklı" 1 "$(in_vm 'foxai-update durum' | grep -c '^\*.*sağlıklı')"
is "nvidia modülü bu kernel için" "$(in_vm uname -r)" "$(in_vm 'modinfo -F vermagic nvidia' | cut -d' ' -f1)"
is "nouveau kapalı" 1 "$(in_vm 'grep -c modprobe.blacklist=nouveau /proc/cmdline')"
in_vm 'foxai-update surucu nouveau 2>&1' | tail -2 | sed 's/^/    /'
restart
is "NVIDIA paketleri gitti" 0 "$(in_vm 'rpm -qa | grep -c kmod-nvidia')"
is "nouveau yeniden açık" 0 "$(in_vm 'grep -c blacklist=nouveau /proc/cmdline')"
is "sistem yine sağlıklı" 1 "$(in_vm 'foxai-update durum' | grep -c '^\*.*sağlıklı')"
finish
