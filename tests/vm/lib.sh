# Common parts of the tests that use one VM each. Sourced with NAME and PORT set.
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export FOXAI_VM_DIR="$HOME/.cache/foxai-os-vm/s-$NAME" FOXAI_VM_PORT="$PORT" FOXAI_VM_MB="${MB:-1536}"
mkdir -p "$FOXAI_VM_DIR"; FAILED=0
# Two runs of one test would share its VM and spoil each other.
exec 9> "$FOXAI_VM_DIR/lock"; flock -n 9 || { echo "$NAME testi zaten çalışıyor" >&2; exit 1; }
vm() { "$HERE/vm.sh" "$@" 9>&-; }
in_vm() { vm ssh "$@"; }
is() { if [ "$2" = "$3" ]; then echo "  PASS: $1"; else echo "  FAIL: $1 (beklenen '$2', gelen '$3')"; FAILED=1; fi; }
has() { case "$3" in *"$2"*) echo "  PASS: $1";; *) echo "  FAIL: $1 ('$2' yok: $3)"; FAILED=1;; esac; }
staged() { in_vm 'foxai-update durum --json' | jq '[.deployments[] | select(.status=="staged")] | length'; }
restart() { # and wait for the judge
    in_vm systemctl reboot; sleep 5; vm wait 150
    for _ in $(seq 120); do in_vm 'foxai-update durum' | grep -q '^\*.*\(sağlıklı\|deneniyor\)' && ! in_vm 'foxai-update durum' | grep -q deneniyor && break; sleep 1; done
}
# Shows the system a device that this VM has not: fake NAME CLASS VENDOR DEVICE
fake() {
    in_vm "mkdir -p /run/pci/$1; cp -P /sys/bus/pci/devices/* /run/pci/ 2>/dev/null
        for l in /run/pci/0000*; do [ -L \$l ] && ln -sfn \$(readlink -f /sys/bus/pci/devices/\${l##*/}) \$l; done
        cd /run/pci/$1; echo 0x$2 > class; echo 0x$3 > vendor; echo 0x$4 > device
        echo pci:v0000${3^^}d0000${4^^}sv00001043sd00001111bc${2:0:2}sc${2:2:2}i${2:4:2} > modalias"
}
fake_on() { in_vm 'mount --bind /run/pci /sys/bus/pci/devices'; }
finish() { [ "$FAILED" = 0 ] && echo "== $NAME: GEÇTİ" || echo "== $NAME: KALDI"; exit "$FAILED"; }
trap 'vm kill' EXIT
