#!/usr/bin/env bash
# Installs FoxAI OS from the ISO on an empty virtual disk, starts it and checks
# identity, disk layout, updating and idle memory.
#   install.sh install | check
# install needs FOXAI_IMAGE, made by iso/system.sh. It is served to the machine
# from here. FOXAI_BOXES=1 takes the old hardware that GNOME Boxes gives to a
# system it does not know: BIOS, IDE disk, slow network card.
# FOXAI_KS=foxai-os.ks installs package by package.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; VM="$HERE/../vm/vm.sh"
WORK="$HOME/.cache/foxai-os-iso"
export FOXAI_VM_DIR="${FOXAI_VM_DIR:-$WORK/vm}" FOXAI_VM_PORT="${FOXAI_VM_PORT:-2370}" FOXAI_VM_MB="${FOXAI_VM_MB:-3072}"
mkdir -p "$FOXAI_VM_DIR"; D="$FOXAI_VM_DIR"; FAILED=0
in_vm() { "$VM" ssh "$@"; }
is() { if [ "$2" = "$3" ]; then echo "  PASS: $1"; else echo "  FAIL: $1 (beklenen '$2', gelen '$3')"; FAILED=1; fi; }

case "${1:-}" in
install)
    IMAGE="$(realpath "${FOXAI_IMAGE:?FOXAI_IMAGE gerekli}")"
    [ "${FOXAI_KS:-}" != foxai-os.ks ] || "$HERE/packages.sh" || exit 1
    DISK=vda; [ -z "${FOXAI_BOXES:-}" ] || DISK=sda
    sed "s|@KEY@|$(cat "$HOME/.cache/foxai-os-vm/key.pub")|; s|vda|$DISK|" "$HERE/unattended.ks" > "$WORK/test.ks"
    # FOXAI_ONLINE=1: from the published release, as a user's computer does it.
    [ -n "${FOXAI_ONLINE:-}" ] || export FOXAI_IMAGE_URL="http://10.0.2.2:8372/$(basename "$IMAGE").part1of2"
    "$HERE/../../iso/build.sh" "$IMAGE" "$WORK/test.ks" > "$WORK/build.log" 2>&1 || { tail "$WORK/build.log"; exit 1; }
    "$HERE/serve.py" 8372 "$(dirname "$IMAGE")" > "$WORK/serve.log" 2>&1 & SERVER=$!
    trap 'kill "$SERVER" 2> /dev/null' EXIT
    rm -f "$D/disk.qcow2"; qemu-img create -q -f qcow2 "$D/disk.qcow2" 40G
    cp /usr/share/edk2/ovmf/OVMF_VARS.fd "$D/vars.fd"
    # The installer switches itself off at the end.
    ISO="$WORK/FoxAI-OS-45-netinst-x86_64-test.iso"
    if [ -n "${FOXAI_BOXES:-}" ]; then
        HARDWARE=(-machine pc,accel=kvm -drive if=ide,index=0,file="$D/disk.qcow2",cache=unsafe -cdrom "$ISO" -boot d
                  -nic user,model=rtl8139 -vga qxl)
    else
        HARDWARE=(-machine q35,accel=kvm -drive if=pflash,format=raw,readonly=on,file=/usr/share/edk2/ovmf/OVMF_CODE.fd
                  -drive if=pflash,format=raw,file="$D/vars.fd" -drive if=virtio,file="$D/disk.qcow2",cache=unsafe,discard=unmap
                  -drive if=none,id=usb,format=raw,readonly=on,file="$ISO" -device qemu-xhci -device usb-storage,drive=usb,bootindex=1
                  -nic user,model=virtio-net-pci -device virtio-vga)
    fi
    BEGIN="$(date +%s)"
    timeout 9000 qemu-system-x86_64 -name foxai-install -cpu host -smp 6 -m "$FOXAI_VM_MB" "${HARDWARE[@]}" \
        -device virtio-rng-pci -display none -serial file:"$D/serial.log" \
        -monitor unix:"$D/monitor",server,nowait || { echo "kurulum bitmedi"; exit 1; }
    echo "  kurulum süresi: $(( $(date +%s) - BEGIN )) sn, açılıştan kapanışa"
    qemu-img info "$D/disk.qcow2" | grep 'disk size'
    cp --reflink=auto "$D/disk.qcow2" "$WORK/installed.qcow2"; cp "$D/vars.fd" "$WORK/installed.fd"
    ;;
check)
    trap '"$VM" kill' EXIT
    "$VM" start; "$VM" wait 180 || exit 1
    is "kimlik" "FoxAI OS 45" "$(in_vm '. /etc/os-release; echo $PRETTY_NAME')"
    is "makine kimliği ve braille anahtarı bu bilgisayara özel" "32 33 0" "$(in_vm 'echo "$(tr -d "\n" < /etc/machine-id | wc -c) $(wc -c < /etc/brlapi.key) $(find /etc/brlapi.key ! -newer /etc/fstab | wc -l)"')"
    is "görüntüden anahtar gelmedi" 0 "$(in_vm 'find /etc/ssh -name "ssh_host_*" ! -newer /etc/fstab | wc -l')"
    is "SELinux" Enforcing "$(in_vm getenforce)"
    is "/var kendi alt biriminde" 1 "$(in_vm 'findmnt -no FSROOT --mountpoint /var | grep -c var')"
    is "güncelleme bu diskte destekleniyor" null "$(in_vm 'foxai-update durum --json' | jq -c .unsupported)"
    is "güncel paketlerle kuruldu" 7.3 "$(in_vm uname -r | cut -d. -f1,2)"
    is "arka planda posta sunucusu ve PackageKit yok" 0 "$(in_vm 'rpm -qa akonadi-server mariadb-server PackageKit | wc -l')"
    is "ilk kurulum sihirbazı atlandı" 0 "$(in_vm 'test -e /etc/plasma-setup-done; echo $?')"
    is "Fedora logoları yok" 0 "$(in_vm 'rpm -q fedora-logos >/dev/null && echo 1 || echo 0')"
    is "Discover sistem paketlerine dokunmuyor" 0 "$(in_vm 'rpm -qa plasma-discover-packagekit plasma-discover-offline-updates | wc -l')"
    is "başarısız servis" 0 "$(in_vm 'systemctl --failed --no-legend | wc -l')"
    is "tuned, abrt ve video köprüsü yok" 0 "$(in_vm 'rpm -qa tuned "abrt*" xwaylandvideobridge rsyslog | wc -l')"
    is "güç profilleri çalışıyor" '"balanced"' "$(in_vm 'busctl get-property net.hadess.PowerProfiles /net/hadess/PowerProfiles net.hadess.PowerProfiles ActiveProfile' | cut -d' ' -f2)"
    is "dokunmatik ekran yokken ekran klavyesi yok" 0 "$(in_vm 'pgrep -c plasma-keyboard')"
    is "gece ve gündüz için yer sorulmuyor" "Source=Times" "$(in_vm 'grep ^Source /usr/share/foxai/xdg/knighttimerc')"
    is "kilit ekranı FoxAI duvar kâğıdında" 1 "$(in_vm 'grep -c wallpapers/FoxAI /usr/share/foxai/xdg/kscreenlockerrc')"
    is "kurulumdaki seçim sisteme geçti" "ada=true gorunsun=true pano=true" "$(in_vm "tr '\n' ' ' < /etc/foxai/masaustu | sed 's/ $//'")"
    is "seçimi herkes okur, yalnız root yazar" "644 root etc_t" "$(in_vm 'stat -c "%a %U %C" /etc/foxai/masaustu | sed "s/[^ ]*:object_r:\([^:]*\):.*/\1/"')"
    is "yeni duvar kâğıdı" 2 "$(in_vm 'ls -d /usr/share/wallpapers/FoxAI-Tan /usr/share/wallpapers/FoxAI | wc -l')"
    is "ev geçmişi zamanlayıcısı" active "$(in_vm systemctl is-active foxai-history.timer)"
    is "yeni uygulamalar kurulu" 6 "$(in_vm 'rpm -q foxai-backup foxai-storage foxai-style foxai-privacy foxai-time foxai-welcome | grep -c ^foxai')"
    is "ev geçmişi bu diskte çalışıyor" 0 "$(in_vm 'foxai-update dosyalar al >/dev/null; echo $?')"
    own="$(sed -n 's/^\([^#|]*\)|.*/foxai-\1/p' "$HERE/../../packaging/foxai-apps/apps.txt" | tr '\n' ' ')"
    is "kendi uygulamalarımızın hepsi kurulu" "$(grep -vc '^#' "$HERE/../../packaging/foxai-apps/apps.txt")" "$(in_vm "rpm -q $own | grep -c '^foxai.*fc45'")"
    is "programlarının eksik kitaplığı yok" 0 "$(in_vm "for p in $own; do rpm -ql \$p | grep ^/usr/bin/ | LC_ALL=C xargs ldd; done | grep -c 'not found'")"
    is "hiçbiri kendiliğinden çalışmıyor" 0 "$(in_vm "for p in $own; do rpm -ql \$p | sed -n 's|^/usr/bin/||p'; done | cut -c1-15 | xargs -n1 pgrep -xc | grep -vc '^0$'")"
    is "biri silinince ötekiler kalıyor" "1 0" "$(in_vm 'dnf5 -y remove foxai-tezgah >/dev/null 2>&1; rpm -q foxai-tezgah >/dev/null; echo -n "$? "; rpm -q foxai-evrak foxai-apps >/dev/null; echo $?')"
    sleep 60
    in_vm 'free -m | sed -n 2p; ps -eo rss,comm --sort=-rss | head -15; systemctl --failed --no-legend; systemd-analyze | head -1'
    [ "$FAILED" = 0 ] && echo "== kurulum: GEÇTİ" || echo "== kurulum: KALDI"; exit "$FAILED" ;;
*) sed -n 2,4p "$0"; exit 2 ;;
esac
