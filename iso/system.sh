#!/usr/bin/env bash
# Makes the system image that the installer unpacks: the package list of
# foxai-os.ks, installed once in a virtual machine with every signature checked.
# Needs no root and mounts nothing on this computer.
#   system.sh OUT.img      also OUT.img.packages, .part1of2, .part2of2, .sha256
# FOXAI_RPMS: our own packages. FOXAI_UNSIGNED=1 takes them without signature,
# for tests only.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"; VM="$ROOT/tests/vm/vm.sh"
OUT="$(realpath -m "${1:?Hedef gerekli}")"; RAW="$OUT.raw"
RPMS="${FOXAI_RPMS:-$ROOT/rust/target/rpm}"
export FOXAI_VM_DIR="$HOME/.cache/foxai-os-iso/system" FOXAI_VM_PORT=2380
export FOXAI_VM_MB="${FOXAI_VM_MB:-2600}" FOXAI_VM_CPUS="${FOXAI_VM_CPUS:-$(nproc)}"
mkdir -p "$FOXAI_VM_DIR"; STEP="$(mktemp -d)"
trap '"$VM" kill || true; rm -rf "$STEP" "$RAW"' EXIT
"$VM" kill || true; "$VM" new
rm -f "$RAW" "$OUT".*; truncate -s 5G "$RAW"
export FOXAI_VM_ARGS="-drive if=none,id=out,file=$RAW,format=raw,cache=unsafe -device virtio-blk-pci,drive=out,serial=out"

mkdir "$STEP/foxai"
LIST="$(sed -n '/^%packages/,/^%end/p' "$ROOT/iso/foxai-os.ks" | grep -vE '^(%|#|$)')"
for p in $(grep '^foxai-' <<< "$LIST") $(sed -n 's/^\([^#|]*\)|.*/foxai-\1/p' "$ROOT/packaging/foxai-apps/apps.txt"); do
    cp "$(ls -t "$RPMS/$p"-[0-9]*.rpm | head -1)" "$STEP/foxai/"
done
# "@^" marks an environment, a minus what stays out.
grep -v '^-' <<< "$LIST" | sed 's/^@^/@/' > "$STEP/want"
sed -n 's/^-//p' <<< "$LIST" | paste -sd, > "$STEP/without"
cp "$ROOT/packaging/foxai-release/SOURCES/RPM-GPG-KEY-foxai-os-45" "$STEP/foxai.key"
cp /usr/share/pki/rpm-gpg/RPM-GPG-KEY-fedora-45-primary "$STEP/fedora.key"
echo "${FOXAI_UNSIGNED:-0}" > "$STEP/unsigned"
tar -C "$STEP" -cf "$STEP/in.tar" foxai want without fedora.key foxai.key unsigned

"$VM" start; "$VM" wait 120; "$VM" put "$STEP/in.tar"
"$VM" ssh bash -s <<'IN'
set -euo pipefail
cd /root; tar xf in.tar; M=/mnt/system; mkdir -p $M
setenforce 0   # the labels of the new system are not those of this machine
printf '[main]\nmax_parallel_downloads=10\nfastestmirror=True\n' > /etc/dnf/dnf.conf
dnf5 -qy install squashfs-tools createrepo_c 2>&1 | tail -3
createrepo_c -q foxai
K=/root
mkdir repos; L='https://mirrors.fedoraproject.org/metalink?arch=x86_64&repo='
for r in fedora-45 updates-released-f45; do
    printf '[%s]\nname=%s\nmetalink=%s%s\ngpgcheck=1\ngpgkey=file://%s\n' $r $r "$L" $r $K/fedora.key
done > repos/build.repo
printf '[foxai-build]\nname=FoxAI\nbaseurl=file:///root/foxai\ngpgcheck=%s\ngpgkey=file://%s/foxai.key\n' \
    $((1 - $(cat unsigned))) $K >> repos/build.repo
mkdir -p $M/{proc,sys,dev,run,etc}
mount -t proc proc $M/proc; mount --rbind /sys $M/sys; mount --make-rslave $M/sys
mount --rbind /dev $M/dev; mount --make-rslave $M/dev
# A kernel package asks for both before it puts itself into /boot.
systemd-machine-id-setup --root=$M > /dev/null; mkdir -p $M/etc/kernel; echo quiet > $M/etc/kernel/cmdline
echo "· paketler $(date +%T)"
mapfile -t WANT < want
if ! dnf5 -y --installroot=$M --use-host-config --setopt=reposdir=/root/repos --setopt=cachedir=/var/tmp/dnf --releasever=45 \
    --exclude="$(cat without)" install "${WANT[@]}" > dnf.log 2>&1; then tail -40 dnf.log; exit 1; fi
grep -iE 'scriptlet failed|error:' dnf.log | head || true
echo "· paketler bitti $(date +%T), $(rpm --root $M -qa | wc -l) paket"
systemctl --root=$M set-default graphical.target 2>&1 | tail -1
systemctl --root=$M preset-all > /dev/null 2>&1 || true
systemctl --root=$M --global preset-all > /dev/null 2>&1 || true
umount -R $M/dev $M/sys $M/proc; cd $M
# What belongs to one computer: the installer makes it anew on each.
rm -rf etc/ssh/ssh_host_* etc/fstab etc/hostname etc/kernel/cmdline etc/default/grub \
    boot/loader boot/grub2/grub.cfg boot/grub2/grubenv boot/*rescue* boot/initramfs-* \
    var/lib/systemd/random-seed var/log/* var/cache/* var/tmp/* tmp/* run/* dev/* root/.bash_history
: > etc/machine-id
setfiles -F -r $M etc/selinux/targeted/contexts/files/file_contexts $M > /dev/null 2>&1 || echo "· etiketler: kod $?"
rpm --root $M -qa --qf '%{NAME}-%{VERSION}-%{RELEASE}.%{ARCH}\n' | sort > /root/packages.txt
echo "· paketleniyor $(date +%T)"; cd /
mksquashfs $M /dev/disk/by-id/virtio-out -noappend -comp zstd -Xcompression-level 19 -b 1M -no-progress -quiet 2>&1 |
    grep -v 'posix_acl' || true
sync; echo "· bitti $(date +%T)"
IN
"$VM" ssh cat /root/packages.txt > "$OUT.packages"
"$VM" stop
# The image ends where its first block says, rounded up to 4 KiB.
SIZE="$(od -An -t u8 -j 40 -N 8 "$RAW" | tr -d ' ')"
truncate -s $(( (SIZE + 4095) / 4096 * 4096 )) "$RAW"; mv "$RAW" "$OUT"
# GitHub takes files below 2 GiB, and two halves also arrive sooner.
HALF=$(( ($(stat -c %s "$OUT") + 1) / 2 ))
head -c "$HALF" "$OUT" > "$OUT.part1of2"; tail -c +$((HALF + 1)) "$OUT" > "$OUT.part2of2"
(cd "$(dirname "$OUT")" && sha256sum "$(basename "$OUT")"{,.part1of2,.part2of2} > "$OUT.sha256")
ls -l "$OUT"*
