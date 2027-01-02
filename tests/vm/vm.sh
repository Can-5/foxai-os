#!/usr/bin/env bash
# Throwaway Fedora VM for update tests. Nothing here touches the host system.
#   vm.sh new | start | stop | kill | ssh CMD... | put FILE... | wait | save NAME | load NAME
set -euo pipefail

DIR="${FOXAI_VM_DIR:-$HOME/.cache/foxai-os-vm}"
HOME_DIR="$HOME/.cache/foxai-os-vm"
BASE="$HOME_DIR/Fedora-Cloud-Base-Generic-45-1.4.x86_64.qcow2"
DISK="$DIR/disk.qcow2"
PORT="${FOXAI_VM_PORT:-2245}"
KEY="$HOME_DIR/key"
SSH_OPTS=(-i "$KEY" -o ServerAliveInterval=15 -o ServerAliveCountMax=8 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null
          -o LogLevel=ERROR -o ConnectTimeout=3 -o BatchMode=yes)

running() { [ -f "$DIR/pid" ] && kill -0 "$(cat "$DIR/pid")" 2>/dev/null; }

vm_ssh() { ssh "${SSH_OPTS[@]}" -p "$PORT" root@127.0.0.1 "$@"; }

case "${1:-}" in
new)
    running && { echo "VM çalışıyor, önce durdurun" >&2; exit 1; }
    [ -f "$KEY" ] || ssh-keygen -q -t ed25519 -N "" -C foxai-vm -f "$KEY"
    mkdir -p "$DIR/seed"
    printf 'instance-id: foxai-test\nlocal-hostname: foxai-test\n' > "$DIR/seed/meta-data"
    printf '#cloud-config\ndisable_root: false\nusers:\n  - name: root\n    ssh_authorized_keys: ["%s"]\n' \
        "$(cat "$KEY.pub")" > "$DIR/seed/user-data"
    xorriso -as mkisofs -quiet -V cidata -J -r -o "$DIR/seed.iso" "$DIR/seed" 2>/dev/null
    rm -f "$DISK"
    qemu-img create -q -f qcow2 -b "$BASE" -F qcow2 "$DISK" 24G
    cp /usr/share/edk2/ovmf/OVMF_VARS.fd "$DIR/vars.fd"
    ;;
start)
    running && exit 0
    : > "$DIR/serial.log"
    # With a console, a test can type into the serial line too.
    SERIAL="file,id=s0,path=$DIR/serial.log"
    [ -z "${FOXAI_VM_CONSOLE:-}" ] || SERIAL="socket,id=s0,path=$DIR/console,server=on,wait=off,logfile=$DIR/serial.log"
    CODE=OVMF_CODE.fd; MACHINE=q35,accel=kvm
    [ -z "${FOXAI_VM_SECUREBOOT:-}" ] || { CODE=OVMF_CODE.secboot.fd; MACHINE="$MACHINE,smm=on"; }
    # FOXAI_VM_BIOS=1 starts the disk the old way, without UEFI.
    FIRMWARE=(-drive if=pflash,format=raw,readonly=on,file=/usr/share/edk2/ovmf/$CODE
              -drive if=pflash,format=raw,file="$DIR/vars.fd")
    [ -z "${FOXAI_VM_BIOS:-}" ] || FIRMWARE=()
    # Without a graphics card every window draws with the processor, which costs
    # memory that a real computer does not use. FOXAI_VM_GPU: a render node.
    SCREEN=(-device virtio-vga -display none)
    [ -z "${FOXAI_VM_GPU:-}" ] || SCREEN=(-device virtio-vga-gl -display "egl-headless,rendernode=$FOXAI_VM_GPU")
    qemu-system-x86_64 -name foxai-test -machine "$MACHINE" -global driver=cfi.pflash01,property=secure,value="$([ "$CODE" = OVMF_CODE.fd ] && echo off || echo on)" -cpu host -smp "${FOXAI_VM_CPUS:-4}" -m "${FOXAI_VM_MB:-3072}" \
        "${FIRMWARE[@]}" \
        -drive if=virtio,file="$DISK",cache=writeback,discard=unmap \
        -drive if=virtio,format=raw,readonly=on,file="$HOME_DIR/seed.iso" \
        -nic user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:"$PORT"-:22 \
        -device virtio-rng-pci "${SCREEN[@]}" ${FOXAI_VM_ARGS:-} \
        -chardev "$SERIAL" -serial chardev:s0 \
        -monitor unix:"$DIR/monitor",server,nowait -pidfile "$DIR/pid" -daemonize
    ;;
wait)
    for _ in $(seq 1 "${2:-90}"); do vm_ssh true 2>/dev/null && exit 0; sleep 1; done
    echo "VM yanıt vermiyor" >&2; tail -c 1500 "$DIR/serial.log" >&2; exit 1
    ;;
stop) vm_ssh systemctl poweroff || true
    for _ in $(seq 1 60); do running || exit 0; sleep 1; done; exit 1 ;;
kill) running && kill -9 "$(cat "$DIR/pid")"; sleep 0.5 ;;
save) running && { echo "önce durdurun" >&2; exit 1; }
    cp --reflink=auto "$DISK" "$DIR/$2.qcow2"; cp "$DIR/vars.fd" "$DIR/$2.fd" ;;
load) running && { echo "önce durdurun" >&2; exit 1; }
    cp --reflink=auto "$HOME_DIR/$2.qcow2" "$DISK"; cp "$HOME_DIR/$2.fd" "$DIR/vars.fd"
    # Firmware settings with Microsoft's keys, as on a bought computer.
    [ -z "${FOXAI_VM_SECUREBOOT:-}" ] || cp /usr/share/edk2/ovmf/OVMF_VARS.secboot.fd "$DIR/vars.fd" ;;
ssh) shift; vm_ssh "$@" ;;
put) shift; scp -q "${SSH_OPTS[@]}" -P "$PORT" "$@" root@127.0.0.1:/root/ ;;
*) sed -n 2,3p "$0"; exit 2 ;;
esac
