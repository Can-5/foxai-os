#!/usr/bin/env bash
# The NVIDIA driver is compiled for the new kernel while the update is made.
# There is no NVIDIA card in the VM: this proves the build, not the picture.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; CACHE="$HOME/.cache/foxai-os-vm"
export FOXAI_VM_DIR="$CACHE/s-nvidia" FOXAI_VM_PORT=2352 FOXAI_VM_MB=3072 FOXAI_VM_CPUS=8
mkdir -p "$FOXAI_VM_DIR"; FAILED=0
vm() { "$HERE/vm.sh" "$@"; }
in_vm() { vm ssh "$@"; }
is() { if [ "$2" = "$3" ]; then echo "  PASS: $1"; else echo "  FAIL: $1 (beklenen '$2', gelen '$3')"; FAILED=1; fi; }
trap 'vm kill' EXIT

vm load installed; vm start; vm wait
# The key comes from a package that Fedora signed.
in_vm 'set -e; dnf5 -y install distribution-gpg-keys
rpm --import /usr/share/distribution-gpg-keys/rpmfusion/RPM-GPG-KEY-rpmfusion-{,non}free-fedora-$(rpm -E %fedora)
dnf5 -y install https://mirrors.rpmfusion.org/{free/fedora/rpmfusion-free,nonfree/fedora/rpmfusion-nonfree}-release-$(rpm -E %fedora).noarch.rpm
dnf5 -y install akmod-nvidia kernel-devel-$(uname -r)' > "$FOXAI_VM_DIR/setup.log" 2>&1 || { tail -5 "$FOXAI_VM_DIR/setup.log"; exit 1; }
in_vm 'rpm -q akmod-nvidia'
before="$(in_vm 'rpm -qa | sort | sha256sum')"

in_vm 'mv /usr/bin/gcc /usr/bin/gcc.away'
answer="$(in_vm 'foxai-update hazirla 2>&1'; echo "kod $?")"
is "derlenemeyen sürücü güncellemeyi durdurdu" 1 "$(grep -c 'sürücüsü .* derlenemedi' <<< "$answer")"
is "hazır güncelleme yok" 0 "$(in_vm 'foxai-update durum --json' | jq '[.deployments[] | select(.status=="staged")] | length')"
in_vm 'mv /usr/bin/gcc.away /usr/bin/gcc'

in_vm 'foxai-update hazirla' | tail -2
is "çalışan sistem değişmedi" "$before" "$(in_vm 'rpm -qa | sort | sha256sum')"
in_vm systemctl reboot; sleep 5; vm wait 120
for _ in $(seq 90); do in_vm 'foxai-update durum' | grep -q '^\*.*sağlıklı' && break; sleep 1; done
is "yeni kernel sağlıklı" 7.3.11-300.fc45.x86_64 "$(in_vm uname -r)"
is "nvidia modülü yeni kernel için" 7.3.11-300.fc45.x86_64 "$(in_vm "modinfo -F vermagic nvidia" | cut -d' ' -f1)"
in_vm 'modinfo -F version nvidia; modinfo -F signer nvidia'
[ "$FAILED" = 0 ] && echo "== NVIDIA: GEÇTİ" || echo "== NVIDIA: KALDI"; exit "$FAILED"
