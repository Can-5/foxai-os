#!/usr/bin/env bash
# Makes the FoxAI OS installer from Fedora's own network installer, which is
# checked first. Needs no root and changes nothing on this computer.
#   build.sh [EXTRA_KICKSTART]   the extra part is for unattended tests only
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="${XDG_CACHE_HOME:-$HOME/.cache}/foxai-os-iso"
MIRROR=https://download.fedoraproject.org/pub/fedora/linux/releases/45/Everything/x86_64/iso
BASE=Fedora-Everything-netinst-x86_64-45-1.4.iso
SUMS=Fedora-Everything-45-1.4-x86_64-CHECKSUM
KEY=/usr/share/pki/rpm-gpg/RPM-GPG-KEY-fedora-45-primary
OUT="$WORK/FoxAI-OS-45-netinst-x86_64${1:+-test}.iso"

mkdir -p "$WORK"; cd "$WORK"
[ -f "$SUMS" ] || curl -sfLO "$MIRROR/$SUMS"
[ -f "$BASE" ] || { curl -fL --retry 5 -C - -o "$BASE.part" "$MIRROR/$BASE" && mv "$BASE.part" "$BASE"; }
gpg --batch --yes --dearmor -o fedora-45.gpg < "$KEY"
gpgv --quiet --keyring "$WORK/fedora-45.gpg" "$SUMS"
sha256sum -c --quiet --ignore-missing "$SUMS"

rm -rf foxai product.img; mkdir foxai
for p in foxai-release foxai-branding foxai-update foxai-hello foxai-driver foxai-security foxai-backup foxai-storage foxai-style foxai-privacy foxai-time foxai-welcome foxai-shell foxai-store foxai-apps $(sed -n 's/^\([^#|]*\)|.*/foxai-\1/p' "$ROOT/packaging/foxai-apps/apps.txt"); do
    cp "$(ls -t "${FOXAI_RPMS:-$ROOT/rust/target/rpm}/$p"-[0-9]*.rpm | head -1)" foxai/
done
CREATEREPO=createrepo_c
if ! command -v createrepo_c > /dev/null; then
    # Used from the cache, not installed.
    if [ ! -x tools/usr/bin/createrepo_c ]; then
        mkdir -p tools/rpm
        dnf5 download -q --resolve --destdir tools/rpm createrepo_c
        for r in tools/rpm/*.x86_64.rpm; do rpm2cpio "$r" | cpio -idmu --quiet -D tools; done
    fi
    export LD_LIBRARY_PATH="$WORK/tools/usr/lib64"; CREATEREPO=tools/usr/bin/createrepo_c
fi
"$CREATEREPO" --quiet foxai; unset LD_LIBRARY_PATH
(cd "$ROOT/iso/installer" && find . | cpio -o --quiet -H newc --owner=0:0) | gzip -9 > product.img
cat "$ROOT/iso/foxai-os.ks" ${1:+"$1"} > foxai-os.ks
if [ -n "${1:-}" ] && [ -n "${FOXAI_TEST_MIRROR:-}" ]; then
    # Tests only: one quick mirror in place of Fedora's list.
    sed -i "s|--metalink=.*repo=fedora-45.*|--url=$FOXAI_TEST_MIRROR/releases/45/Everything/x86_64/os/|; s|--metalink=.*repo=updates-released.*|--baseurl=$FOXAI_TEST_MIRROR/updates/45/Everything/x86_64/|" foxai-os.ks
fi

rm -f "$OUT" step.iso
mkksiso --skip-mkefiboot --no-md5sum -V FoxAI-OS-45 --ks foxai-os.ks -a foxai \
    -R 'Fedora 45' 'FoxAI OS 45' -R 'set timeout=60' 'set timeout=10' "$BASE" step.iso

# UEFI starts from a small partition of its own with a copy of the menu.
# mkksiso needs root to renew it, mtools does not.
read -r first count < <(xorriso -indev "$BASE" -report_system_area plain 2>/dev/null |
    awk '/^GPT start and size :   2/ {print $7, $8}')
dd if="$BASE" of=efi.img bs=512 skip="$first" count="$count" status=none
rm -f grub.cfg; xorriso -osirrox on -indev step.iso -extract /EFI/BOOT/grub.cfg grub.cfg 2>/dev/null
grep -q 'inst.ks=.*foxai-os.ks' grub.cfg && ! grep -q 'Fedora-E-dvd' grub.cfg
chmod u+w grub.cfg; mcopy -o -i efi.img grub.cfg ::/EFI/BOOT/grub.cfg
xorriso -indev step.iso -outdev "$OUT" -map product.img /images/product.img -boot_image any replay \
    -append_partition 2 C12A7328-F81F-11D2-BA4B-00A0C93EC93B efi.img 2>&1 | LC_ALL=C grep -iE 'failure|sorry' || true
[ -s "$OUT" ]; rm -f step.iso
implantisomd5 "$OUT" > /dev/null
sha256sum "$(basename "$OUT")" > "$OUT.sha256"
ls -lh "$OUT"
