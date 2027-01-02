#!/usr/bin/env bash
# Makes the FoxAI OS installer from Fedora's own network installer, which is
# checked first. Needs no root and changes nothing on this computer.
#   build.sh SYSTEM.img [EXTRA_KICKSTART]
# SYSTEM.img comes from system.sh. The installer fetches it from the release of
# this version, or from FOXAI_IMAGE_URL. The extra part is for unattended tests.
# FOXAI_KS=foxai-os.ks tests the second way, package by package.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="${XDG_CACHE_HOME:-$HOME/.cache}/foxai-os-iso"
MIRROR=https://download.fedoraproject.org/pub/fedora/linux/releases/45/Everything/x86_64/iso
BASE=Fedora-Everything-netinst-x86_64-45-1.4.iso
SUMS=Fedora-Everything-45-1.4-x86_64-CHECKSUM
KEY=/usr/share/pki/rpm-gpg/RPM-GPG-KEY-fedora-45-primary
IMAGE="$(realpath "${1:?Sistem görüntüsü gerekli}")"; shift
VERSION="$(sed -n 's/^Version: *//p' "$ROOT/packaging/foxai-update/foxai-update.spec")"
URL="${FOXAI_IMAGE_URL:-https://github.com/Can-5/foxai-os/releases/download/v45-$VERSION/FoxAI-OS-45-$VERSION-system.img.part1of2}"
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
# Our download in place of Anaconda's. The patch fails when Anaconda changes.
rm -rf stage product; mkdir stage; cp -R "$ROOT/iso/installer" product
xorriso -osirrox on -indev "$BASE" -extract /images/install.img stage/install.img 2> /dev/null
CODE=usr/lib64/python3.15/site-packages/pyanaconda/modules/payloads
unsquashfs -q -n -no-xattrs -d stage/root stage/install.img "$CODE/payload/live_image/installation.py" "$CODE/source/live_image/initialization.py" > /dev/null
patch -s -p1 -d "stage/root/$CODE" < "$ROOT/iso/installer-code/anaconda.patch"
sed "s/^SIZE = 0$/SIZE = $(stat -c %s "$IMAGE")/" "$ROOT/iso/installer-code/foxai_image.py" > "stage/root/$CODE/payload/live_image/foxai_image.py"
chmod -R u+rwX stage/root; cp -R stage/root/. product/; rm -rf stage
# The second way fetches its packages from the quickest mirror as well.
install -Dm0644 "$ROOT/rust/repos/foxai-dnf.conf" product/usr/share/dnf5/libdnf.conf.d/40-foxai.conf
(cd product && find . | cpio -o --quiet -H newc --owner=0:0) | gzip -9 > product.img
SUM="$(sha256sum "$IMAGE" | cut -d' ' -f1)"
sed "s|@URL@|$URL|; s|@SUM@|$SUM|" "$ROOT/iso/foxai-image.ks" | cat - ${1:+"$1"} > foxai-image.ks
cat "$ROOT/iso/foxai-os.ks" ${1:+"$1"} > foxai-os.ks
if [ -n "${1:-}" ] && [ -n "${FOXAI_TEST_MIRROR:-}" ]; then
    # Tests only: one quick mirror in place of Fedora's list.
    sed -i "s|--metalink=.*repo=fedora-45.*|--url=$FOXAI_TEST_MIRROR/releases/45/Everything/x86_64/os/|; s|--metalink=.*repo=updates-released.*|--baseurl=$FOXAI_TEST_MIRROR/updates/45/Everything/x86_64/|" foxai-os.ks
fi

rm -f "$OUT" step.iso
mkksiso --skip-mkefiboot --no-md5sum -V FoxAI-OS-45 --ks foxai-os.ks -a foxai -a foxai-image.ks \
    -R 'Fedora 45' 'FoxAI OS 45' -R 'set timeout=60' 'set timeout=10' "$BASE" step.iso

# The menu: first the image, then the same system package by package.
menu() {
    rm -f "$2"; xorriso -osirrox on -indev step.iso -extract "$1" "$2" 2> /dev/null; chmod u+w "$2"
    grep -q 'inst.ks=.*foxai-os.ks' "$2" && ! grep -q 'Fedora-E-dvd' "$2"
    python3 -I "$ROOT/iso/menu.py" "$2" "${FOXAI_KS:-foxai-image.ks}"
}
menu /boot/grub2/grub.cfg grub-bios.cfg; menu /EFI/BOOT/grub.cfg grub.cfg
# UEFI starts from a small partition of its own with a copy of the menu.
# mkksiso needs root to renew it, mtools does not.
read -r first count < <(xorriso -indev "$BASE" -report_system_area plain 2>/dev/null |
    awk '/^GPT start and size :   2/ {print $7, $8}')
dd if="$BASE" of=efi.img bs=512 skip="$first" count="$count" status=none
mcopy -o -i efi.img grub.cfg ::/EFI/BOOT/grub.cfg
xorriso -indev step.iso -outdev "$OUT" -map product.img /images/product.img \
    -map grub-bios.cfg /boot/grub2/grub.cfg -map grub.cfg /EFI/BOOT/grub.cfg -boot_image any replay \
    -append_partition 2 C12A7328-F81F-11D2-BA4B-00A0C93EC93B efi.img 2>&1 | LC_ALL=C grep -iE 'failure|sorry' || true
[ -s "$OUT" ]; rm -f step.iso
implantisomd5 "$OUT" > /dev/null
sha256sum "$(basename "$OUT")" > "$OUT.sha256"
ls -lh "$OUT"
