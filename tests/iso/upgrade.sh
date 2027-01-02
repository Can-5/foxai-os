#!/usr/bin/env bash
# Brings an older installation (made by install.sh) up to
# date from the published package source, as a user's computer would do it.
#   upgrade.sh DISK.qcow2 FIRMWARE.fd [VERSION]   both are copied, not changed
# With VERSION, 0.2.0 for example, a newer disk is first taken back to the
# packages of that time from the same source.
# FOXAI_PAGES: a folder made by packaging/repo/make.sh that is not published yet;
# it is served to the VM only, and its signatures are checked just the same.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; VM="$HERE/../vm/vm.sh"
DISK="$(realpath "${1:?Disk gerekli}")"; FIRMWARE="$(realpath "${2:?Firmware gerekli}")"
SOURCE=https://can-5.github.io/foxai-os/repo/45/x86_64
KEY="$HERE/../../packaging/foxai-release/SOURCES/RPM-GPG-KEY-foxai-os-45"
export FOXAI_VM_DIR="$HOME/.cache/foxai-os-iso/upgrade" FOXAI_VM_PORT=2371 FOXAI_VM_MB="${FOXAI_VM_MB:-2048}"
mkdir -p "$FOXAI_VM_DIR"; FAILED=0
in_vm() { "$VM" ssh "$@"; }
is() { if [ "$2" = "$3" ]; then echo "  PASS: $1"; else echo "  FAIL: $1 (beklenen '$2', gelen '$3')"; FAILED=1; fi; }
newest() { in_vm "dnf5 -q --repo=foxai repoquery --latest-limit=1 --qf '%{version}-%{release}' $1"; }
version() { in_vm "rpm -q --qf '%{VERSION}-%{RELEASE}' $1"; }
trap '"$VM" kill' EXIT
cp --reflink=auto "$DISK" "$FOXAI_VM_DIR/disk.qcow2"; cp "$FIRMWARE" "$FOXAI_VM_DIR/vars.fd"
"$VM" start; "$VM" wait 180 || exit 1
NEW="${NEW:-foxai-backup foxai-storage foxai-style foxai-privacy foxai-time foxai-welcome}"
if [ -n "${3:-}" ]; then
    old=""; for p in update hello driver security shell; do old="$old foxai-$p-$3"; done
    # Before 0.4.0 the newer programs did not exist. Later ones have them, and
    # what a person removed does not come back with an update.
    case "$3" in
    0.[1-3].*) in_vm "dnf5 -y remove foxai-apps $NEW" 2>&1 | tail -1; THERE=0 ;;
    *) for p in $NEW; do old="$old $p-$3"; done; THERE="$(wc -w <<< "$NEW")" ;;
    esac
    in_vm "dnf5 -y --refresh install --allow-downgrade $old" 2>&1 | tail -1
    is "eski sürüme inildi" "$3" "$(in_vm "rpm -q --qf '%{VERSION}' foxai-update")"
    [ "$FAILED" = 0 ] || exit 1
    is "programlar o günkü gibi" "$THERE" "$(in_vm "rpm -qa $NEW | wc -l")"
fi
BEFORE="$(version foxai-update)"
echo "  önce: $(version foxai-update), $(version foxai-release), $(in_vm uname -r)"
in_vm 'echo benim > /etc/deneme-ayar'
# Releases before 45-3 do not know the source yet: once by hand.
"$VM" put "$KEY"
in_vm "rpm --import /root/$(basename "$KEY") && dnf5 -y install $SOURCE/foxai-release-45-3.fc45.noarch.rpm" 2>&1 | tail -2
if [ -n "${FOXAI_PAGES:-}" ]; then
    python3 -I -m http.server 8371 --bind 127.0.0.1 --directory "$FOXAI_PAGES" > /dev/null 2>&1 & SERVER=$!
    trap 'kill "$SERVER"; "$VM" kill' EXIT
    in_vm "sed -i 's|https://can-5.github.io/foxai-os/|http://10.0.2.2:8371/|' /etc/yum.repos.d/foxai*.repo; grep -h '^baseurl' /etc/yum.repos.d/foxai*.repo; dnf5 clean all" | sed 's/^/  /'
fi
is "imzalı kaynak okunuyor" 0 "$(in_vm 'dnf5 -y --refresh --repo=foxai repoquery foxai-shell >/dev/null 2>&1; echo $?')"
in_vm 'foxai-update hazirla 2>&1; echo "kod $?"' | tail -4 | sed 's/^/    /'
is "çalışan sistem değişmedi" "$BEFORE" "$(version foxai-update)"
in_vm systemctl reboot; sleep 5; "$VM" wait 240 || exit 1
for _ in $(seq 90); do in_vm 'foxai-update durum' 2>/dev/null | grep -q '^\*.*sağlıklı' && break; sleep 2; done
is "yeni sistem sağlıklı" 1 "$(in_vm 'foxai-update durum' | grep -c '^\*.*sağlıklı')"
is "foxai-update yeni" "$(newest foxai-update)" "$(version foxai-update)"
is "foxai-hello yeni" "$(newest foxai-update)" "$(version foxai-hello)"
is "yeni uygulamalar da geldi" "$(wc -w <<< "$NEW")" "$(in_vm "rpm -q $NEW | grep -c '^foxai.*fc45'")"
is "restic de geldi" 0 "$(in_vm 'rpm -q restic >/dev/null; echo $?')"
is "foxai-branding yeni" "$(newest foxai-branding)" "$(version foxai-branding)"
is "dokunmatik ekran yokken ekran klavyesi yok" 0 "$(in_vm 'pgrep -c plasma-keyboard')"
is "paket imzası FoxAI'nin" 1 "$(in_vm 'rpm -q --qf "%{OPENPGP:pgpsig}\n" foxai-update' | grep -c d7219aab9dc90fcd)"
is "ada ve pano sorulmadan açılmadı" 1 "$(in_vm 'test -e /etc/foxai/masaustu; echo $?')"
is "kullanıcının ayarı duruyor" benim "$(in_vm 'cat /etc/deneme-ayar')"
is "kernel listesi kabul edildi" 0 "$(in_vm 'foxai-update kanallar >/dev/null 2>&1; echo $?')"
in_vm 'foxai-update durum; foxai-update kanallar; systemctl --failed --no-legend' | sed 's/^/    /'
[ "$FAILED" = 0 ] && echo "== yükseltme: GEÇTİ" || echo "== yükseltme: KALDI"; exit "$FAILED"
