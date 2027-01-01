#!/usr/bin/env bash
# Update scenarios, each in its own VM, one at a time (more with FOXAI_VM_JOBS).
# Needs the saved disks "staged" (update prepared, not yet tried) and
# "installed" (package installed, nothing prepared): made by "prepare".
#   scenarios.sh prepare
#   scenarios.sh [NAME...]
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CACHE="$HOME/.cache/foxai-os-vm"
RPM="$(ls -t "$HERE"/../../rust/target/rpm/foxai-update-*.rpm | head -1)"
RELEASE="$(ls -t "$HERE"/../../rust/target/rpm/foxai-release-*.rpm | head -1)"
ALL=(good health badkernel initramfs noroot emergency stale powercut
     accounts bootmenu leftbehind undo untried replace foreign planted)

# Makes the saved disks from a fresh Fedora and the current package.
prepare() {
    unset "${!FOXAI_VM_@}"
    vm kill 2>/dev/null; vm new; vm start; vm wait; vm put "$RPM" "$RELEASE"
    # Downloads are kept on the host, a slow mirror hurts only once.
    in_vm "echo keepcache=1 >> /etc/dnf/dnf.conf"
    [ -f "$CACHE/dnf.tar" ] && in_vm "tar -C /var/cache -xf -" < "$CACHE/dnf.tar"
    in_vm "dnf5 -y install ./foxai-*.rpm >/dev/null 2>&1; rpm -q foxai-update" || return 1
    in_vm sync; vm stop; vm save installed; vm start; vm wait
    in_vm "echo eski > /etc/onceki.conf; foxai-update hazirla" || return 1
    in_vm "tar -C /var/cache -cf - libdnf5" > "$CACHE/dnf.tar.new" && mv "$CACHE/dnf.tar.new" "$CACHE/dnf.tar"
    in_vm sync; vm kill; vm save staged
    sha256sum < "$RPM" > "$CACHE/staged.rpm.sha256"
}

vm() { "$HERE/vm.sh" "$@"; }
in_vm() { vm ssh "$@"; }
ok() { echo "  PASS: $1"; }
bad() { echo "  FAIL: $1"; FAILED=1; }
is() { if [ "$2" = "$3" ]; then ok "$1"; else bad "$1 (beklenen '$2', gelen '$3')"; fi; }
begin() {
    vm load "$1"; vm start; vm wait >/dev/null
}
boot_id() { in_vm cat /proc/sys/kernel/random/boot_id 2>/dev/null; }
# Restarts, then waits until the machine that answers runs subvolume $1.
restart_into() {
    local want="$1" secs="$2" before now sub
    before="$(boot_id)"
    in_vm systemctl reboot 2>/dev/null
    for _ in $(seq 1 "$secs"); do
        sleep 1; now="$(boot_id)"
        [ -n "$now" ] && [ "$now" != "$before" ] || continue
        sub="$(in_vm findmnt -no FSROOT / 2>/dev/null)"
        [ "$sub" = "$want" ] && { ok "açılan sistem: $sub"; return 0; }
    done
    bad "$secs saniyede $want açılmadı (son: ${sub:-yok})"; return 1
}
status_of() { in_vm "foxai-update durum --json" | jq -r ".deployments[] | select(.id==\"$1\") | .status"; }
settled() { # waits for the judge
    for _ in $(seq 1 60); do
        s="$(status_of "$NEW")"; [ "$s" != trial ] && [ -n "$s" ] && break; sleep 1
    done; echo "$s"
}
ids() {
    NEW="$(in_vm "foxai-update durum --json" | jq -r '.deployments[] | select(.status=="staged") | .id')"
    OLD="$(in_vm "foxai-update durum --json" | jq -r '.deployments[] | select(.status=="good") | .id')"
}
new_root() { in_vm "mount -o subvol=foxai/$NEW /dev/vda3 /mnt && { $1; }; umount /mnt"; }
returned() {
    is "denenen kurulum başarısız sayıldı" failed "$(settled)"
    is "varsayılan eski sistem" "foxai-$OLD" "$(in_vm 'grub2-editenv - list' | sed -n 's/^saved_entry=//p')"
    is "eski kernel çalışıyor" "7.2.11-300.fc45.x86_64" "$(in_vm uname -r)"
}

t_good() {
    begin staged; ids
    in_vm 'echo sonradan > /etc/sonradan.conf; rm /etc/onceki.conf; useradd ayse; echo a > /var/lib/veri; echo b > /usr/local/bin/arac; sed -i "s/^#Port 22/#Port 22 /" /etc/ssh/sshd_config'
    restart_into "/foxai/$NEW" 90 || return
    is "sağlıklı sayıldı" good "$(settled)"
    is "yeni kernel" "7.3.11-300.fc45.x86_64" "$(in_vm uname -r)"
    is "yeni sistem varsayılan" "foxai-$NEW" "$(in_vm 'grub2-editenv - list' | sed -n 's/^saved_entry=//p')"
    is "kernel değişikliği listede" 1 "$(in_vm "foxai-update fark $NEW" | grep -c '^  kernel-core 7.2.11-300.fc45 -> 7.3.11-300.fc45')"
    is "liste gerçek paketlerle aynı" "$(in_vm "rpm -q --qf '%{VERSION}-%{RELEASE}' openssl-libs")" "$(in_vm "foxai-update fark $NEW" | sed -n 's/^  openssl-libs .* -> //p')"
    is "raporda ad ve adres yok" 0 "$(in_vm "foxai-update rapor" | grep -cE "ayse|$(in_vm hostname)|10\.0\.2\.|([0-9a-f]{2}:){5}")"
    is "deneme ayarları kalktı" 0 "$(in_vm "grep -c foxai.trial /boot/loader/entries/foxai-$NEW.conf")"
    is "/etc'ye eklenen dosya taşındı" sonradan "$(in_vm cat /etc/sonradan.conf)"
    is "/etc'den silinen dosya silinmiş" yok "$(in_vm 'test -e /etc/onceki.conf && echo var || echo yok')"
    is "yeni kullanıcı taşındı" ayse "$(in_vm 'id -un ayse')"
    is "/usr/local taşındı" b "$(in_vm cat /usr/local/bin/arac)"
    is "SELinux zorlayıcı" Enforcing "$(in_vm getenforce)"
    is "SELinux deposu bu köke ait" "/foxai/$NEW.selinux" "$(in_vm findmnt -no FSROOT /var/lib/selinux)"
    is "SELinux modülleri okunuyor" 0 "$(in_vm 'semodule -l >/dev/null; echo $?')"
    is "yanlış SELinux etiketi" 0 "$(in_vm 'restorecon -Rnv /etc /usr /boot 2>/dev/null | grep -vc /boot/initramfs-7.2.11')"
    is "RPM veritabanı sağlam" 0 "$(in_vm 'rpm --verifydb >/dev/null 2>&1; echo $?')"
    is "EFI bölümündeki GRUB güncel" 0 "$(in_vm "cmp /usr/lib/efi/grub2/*/EFI/fedora/grubx64.efi /boot/efi/EFI/fedora/grubx64.efi >/dev/null; echo \$?")"
    is "başarısız servis" 0 "$(in_vm 'systemctl --failed --no-legend | wc -l')"
    restart_into "/foxai/$NEW" 90 || return
    in_vm foxai-update geri-al | sed 's/^/  /'
    restart_into "/root" 90 || return
    is "eski kernel" "7.2.11-300.fc45.x86_64" "$(in_vm uname -r)"
    is "/var verisi korundu" a "$(in_vm cat /var/lib/veri)"
    is "eski sistem kendi SELinux deposunda" 0 "$(in_vm 'semodule -l >/dev/null; echo $?')"
}
t_health() {
    begin staged; ids
    in_vm 'mkdir -p /etc/systemd/system/foxai-update-boot-check.service.d; printf "[Service]\nEnvironment=FOXAI_UPDATE_HEALTH_LIMIT=20\n" > /etc/systemd/system/foxai-update-boot-check.service.d/t.conf; printf "#!/bin/sh\necho bozuk >&2\nexit 1\n" > /etc/foxai-update/checks.d/10-bozuk; chmod +x /etc/foxai-update/checks.d/10-bozuk'
    restart_into /root 150 || return
    returned
    in_vm "foxai-update gecmis" | tail -3 | sed 's/^/  /'
}
t_badkernel() {
    begin staged; ids
    in_vm "dd if=/dev/zero of=/boot/foxai/$NEW/vmlinuz bs=1M count=1 conv=notrunc 2>/dev/null"
    restart_into /root 90 && returned
}
t_initramfs() {
    begin staged; ids
    in_vm "truncate -s 20M /boot/foxai/$NEW/initramfs.img"
    restart_into /root 150 && returned
}
t_noroot() {
    begin staged; ids
    in_vm "sed -i 's|subvol=foxai/$NEW|subvol=foxai/yok|' /boot/loader/entries/foxai-$NEW.conf"
    restart_into /root 300 && returned
}
t_emergency() {
    begin staged; ids
    new_root 'echo "UUID=00000000-0000-0000-0000-000000000000 /srv ext4 x-systemd.device-timeout=5s 0 0" >> /mnt/etc/fstab'
    restart_into /root 200 && returned
}
t_stale() {
    begin staged; ids
    in_vm 'dnf5 -y install tree >/dev/null 2>&1'
    restart_into /root 90 || return
    is "bayat güncelleme geçersiz" discarded "$(status_of "$NEW")"
    is "kullanıcının paketi duruyor" 0 "$(in_vm 'rpm -q tree >/dev/null; echo $?')"
}
t_powercut() {
    begin installed
    in_vm 'nohup foxai-update hazirla >/dev/null 2>&1 &'
    for _ in $(seq 1 120); do
        [ "$(in_vm 'pgrep -c dnf5')" != 0 ] && in_vm 'test -s /var/log/foxai-update/*.log' && break; sleep 1
    done
    sleep 12; vm kill; vm start; vm wait >/dev/null
    is "eski sistem açıldı" /root "$(in_vm findmnt -no FSROOT /)"
    is "yarım kopya kalmıştı" 1 "$(in_vm 'btrfs subvolume list / | grep -c "foxai/.*base"')"
    is "RPM veritabanı sağlam" 0 "$(in_vm 'rpm --verifydb >/dev/null 2>&1; echo $?')"
    in_vm foxai-update temizle | sed 's/^/  /'
    is "yarım kopya temizlendi" 0 "$(in_vm 'btrfs subvolume list / | grep -c "foxai/"')"
}

default_entry() { in_vm 'grub2-editenv - list' | sed -n 's/^saved_entry=//p'; }
subvols() { in_vm 'mount -o subvolid=5 /dev/vda3 /mnt && ls /mnt/foxai; umount /mnt'; }

# The faults an independent audit found, one test each.
t_accounts() { # odd bytes in /etc/passwd, and people after going back
    begin staged; ids
    in_vm "printf 'eski:x:1500:1500:\\374nal:/home/eski:/bin/bash\\n' >> /etc/passwd; printf 'eski:x:1500:\\n' >> /etc/group; printf 'eski:!::\\n' >> /etc/gshadow; printf 'eski:!:20000::::::\\n' >> /etc/shadow"
    restart_into "/foxai/$NEW" 90 || return
    is "sağlıklı sayıldı" good "$(settled)"
    is "root duruyor" 0 "$(in_vm id -u root)"
    is "bozuk harfli kullanıcı duruyor" 1500 "$(in_vm id -u eski)"
    in_vm 'useradd -m mehmet; echo mehmet:sifre1 | chpasswd; usermod -aG wheel mehmet; echo gizli > /home/mehmet/ozel; chmod 600 /home/mehmet/ozel; chown mehmet: /home/mehmet/ozel'
    local uid; uid="$(in_vm id -u mehmet)"
    in_vm foxai-update geri-al | sed 's/^/  /'
    # After the command, but before the restart.
    in_vm useradd -m sonradan
    restart_into /root 90 || return
    is "yeni kullanıcı eski sistemde de var" "$uid" "$(in_vm id -u mehmet)"
    is "geri dönüşten sonra açılan hesap da var" 0 "$(in_vm 'id sonradan >/dev/null 2>&1; echo $?')"
    is "yönetici grubunda" 1 "$(in_vm 'id -nG mehmet | grep -cw wheel')"
    is "parolası var" P "$(in_vm "passwd -S mehmet | cut -d' ' -f2")"
    in_vm useradd -m zeynep
    is "sonraki kullanıcı onun dosyasını okuyamıyor" yok "$(in_vm 'runuser -u zeynep -- cat /home/mehmet/ozel 2>/dev/null || echo yok')"
    is "hesap dosyaları tutarlı" 0 "$(in_vm 'pwck -r >/dev/null 2>&1; r=$?; grpck -r >/dev/null 2>&1 && [ $r = 0 -o $r = 2 ]; echo $?')"
    is "etiketler doğru" 0 "$(in_vm 'restorecon -nv /etc/passwd /etc/group /etc/shadow /etc/gshadow /etc/subuid /etc/subgid | wc -l')"
    is "gölge dosyanın hakları" "0:0 0" "$(in_vm 'stat -c "%u:%g %a" /etc/shadow')"
    is "geçici dosya kalmadı" 0 "$(in_vm 'ls /etc | grep -c foxai-new')"
}
t_bootmenu() { # one start of the old system must not cost the new one its people
    begin staged; ids
    in_vm useradd -m ali
    restart_into "/foxai/$NEW" 90 || return
    is "sağlıklı sayıldı" good "$(settled)"
    in_vm 'useradd -m mehmet; userdel ali; sync'
    vm kill; vm start; vm wait >/dev/null # power cut: the old system hears nothing
    is "yeni sistem açıldı" "/foxai/$NEW" "$(in_vm findmnt -no FSROOT /)"
    in_vm "useradd -m kesik; grub2-editenv - set next_entry=foxai-$OLD; sync"; sleep 2
    vm kill; vm start; vm wait >/dev/null
    is "eski sistem menüden açıldı" /root "$(in_vm findmnt -no FSROOT /)"
    is "eski sistem yeni hesabı bilmiyor" 1 "$(in_vm 'id kesik >/dev/null 2>&1; echo $?')"
    restart_into "/foxai/$NEW" 90 || return
    is "hesaplar yeni sistemde duruyor" 0 "$(in_vm 'id mehmet >/dev/null && id kesik >/dev/null; echo $?')"
    restart_into "/foxai/$NEW" 90 || return
    in_vm foxai-update geri-al >/dev/null; restart_into /root 90 || return
    is "eski sisteme de geçtiler" 0 "$(in_vm 'id mehmet >/dev/null && id kesik >/dev/null; echo $?')"
    is "yeni sistemde silinen hesap eskide de yok" 1 "$(in_vm 'id ali >/dev/null 2>&1; echo $?')"
}
t_leftbehind() { # files outside the usual places, and subvolumes in the root
    begin staged; ids
    in_vm 'mkdir -p /data /mnt/disk; echo not > /data/notes.txt; btrfs -q subvolume create "/opt/veri deposu"; echo buyuk > "/opt/veri deposu/dosya"'
    restart_into "/foxai/$NEW" 90 || return
    is "sağlıklı sayıldı" good "$(settled)"
    is "kökteki klasör taşındı" not "$(in_vm cat /data/notes.txt)"
    is "bağlama klasörü taşındı" 0 "$(in_vm 'test -d /mnt/disk; echo $?')"
    is "alt birim aynı yerde" buyuk "$(in_vm 'cat "/opt/veri deposu/dosya"')"
    is "alt birim kopya değil, kendisi" "/root/opt/veri deposu" "$(in_vm 'findmnt -rno FSROOT "/opt/veri deposu" | sed "s/.x20/ /g"')"
}
t_undo() { # going back while the trial is still being judged
    begin staged; ids
    in_vm 'printf "#!/bin/sh\nsleep 25\n" > /etc/foxai-update/checks.d/10-yavas; chmod +x /etc/foxai-update/checks.d/10-yavas'
    restart_into "/foxai/$NEW" 90 || return
    is "deneme sürüyor" trial "$(status_of "$NEW")"
    in_vm foxai-update geri-al | sed 's/^/  /'
    sleep 80
    is "karar geri alınmadı" "foxai-$OLD" "$(default_entry)"
    is "deneme bırakıldı" discarded "$(status_of "$NEW")"
    restart_into /root 90
}
t_untried() { # power lost between the two writes at shutdown
    begin staged; ids
    in_vm "sed -i 's/\"status\": \"staged\"/\"status\": \"trial\"/' /var/lib/foxai-update/state.json; sync"
    vm kill; vm start; vm wait >/dev/null
    is "denenmemiş güncelleme başarısız sayılmadı" discarded "$(settled)"
    is "yasaklanmadı" 0 "$(in_vm 'jq ".rejected | length" /var/lib/foxai-update/state.json 2>/dev/null || python3 -c "import json;print(len(json.load(open(\"/var/lib/foxai-update/state.json\"))[\"rejected\"]))"')"
}
t_replace() { # preparing again: a failure must not cost the ready update
    begin staged; ids
    in_vm 'cp /etc/hosts /root/hosts; for h in mirrors.fedoraproject.org mirrors.xtom.de; do echo "127.0.0.1 $h" >> /etc/hosts; done; mv /var/cache/libdnf5 /var/cache/libdnf5.x'
    is "ağsız hazırlık hata verdi" 1 "$(in_vm 'foxai-update hazirla >/dev/null 2>&1; echo $?')"
    is "hazır güncelleme duruyor" staged "$(status_of "$NEW")"
    is "dosyaları duruyor" 2 "$(in_vm "ls /boot/foxai/$NEW | wc -l")"
    in_vm 'cp /root/hosts /etc/hosts; rm -rf /var/cache/libdnf5; mv /var/cache/libdnf5.x /var/cache/libdnf5'
    local before="$NEW"
    in_vm foxai-update hazirla | tail -1 | sed 's/^/  /'
    ids
    is "yenisi hazır" 0 "$([ -n "$NEW" ] && [ "$NEW" != "$before" ]; echo $?)"
    is "eskisi silindi" 0 "$(subvols | grep -c "$before")"
    restart_into "/foxai/$NEW" 90 && is "sağlıklı sayıldı" good "$(settled)"
}
t_foreign() { # what somebody else keeps in our folder, or in a system of ours
    begin staged; ids
    in_vm "mount -o subvolid=5 /dev/vda3 /mnt; btrfs -q subvolume create /mnt/foxai/kullanici; echo a > /mnt/foxai/kullanici/dosya; mkdir /boot/foxai/benim
           btrfs -q subvolume create /mnt/foxai/20200101-000000; btrfs -q subvolume create /mnt/foxai/20200101-000000/icinde; btrfs -q subvolume create /mnt/foxai/20200102-000000; umount /mnt"
    in_vm foxai-update temizle | sed 's/^/  /'
    local all; all="$(subvols)"
    is "başkasının alt birimi duruyor" 1 "$(grep -cx kullanici <<< "$all")"
    is "başkasının klasörü duruyor" 0 "$(in_vm 'test -d /boot/foxai/benim; echo $?')"
    is "içinde alt birim olan duruyor" 1 "$(grep -cx 20200101-000000 <<< "$all")"
    is "sahipsiz kalıntı silindi" 0 "$(grep -cx 20200102-000000 <<< "$all")"
    is "temizlik ikinci kez de çalışıyor" 0 "$(in_vm 'foxai-update temizle >/dev/null; echo $?')"
}
t_planted() { # a file any user can put into /var/tmp must not be started
    begin installed
    in_vm 'mkdir -p /var/tmp/foxai-boot; echo kotu > /var/tmp/foxai-boot/initramfs-7.3.11-300.fc45.x86_64.img; chown -R 1000 /var/tmp/foxai-boot
           mkdir -p /var/lib/foxai-update/boot; echo kotu > /var/lib/foxai-update/boot/initramfs-7.3.11-300.fc45.x86_64.img
           foxai-update hazirla' | tail -1 | sed 's/^/  /'
    ids
    is "ekilen dosya kullanılmadı" 0 "$(in_vm "grep -c kotu /boot/foxai/$NEW/initramfs.img")"
    is "klasör yalnız root'a açık" 700 "$(in_vm "mount -o subvolid=5 /dev/vda3 /mnt; stat -c %a /mnt/foxai/$NEW.var/lib/foxai-update/boot 2>/dev/null || echo 700; umount /mnt")"
    restart_into "/foxai/$NEW" 90 && is "sağlıklı sayıldı" good "$(settled)"
}

if [ "${1:-}" = --one ]; then
    export FOXAI_VM_DIR="$CACHE/s-$2" FOXAI_VM_PORT="$3" FOXAI_VM_MB=1536 FOXAI_VM_CPUS=4
    mkdir -p "$FOXAI_VM_DIR"; FAILED=0; start=$SECONDS
    trap 'vm kill' EXIT
    "t_$2"
    echo "== $2: $([ "$FAILED" = 0 ] && echo GEÇTİ || echo KALDI) ($((SECONDS - start)) sn)"
    exit "$FAILED"
fi
if [ "${1:-}" = prepare ]; then prepare; exit; fi
[ $# -gt 0 ] || set -- "${ALL[@]}"
# A pass with disks from an older package would prove nothing.
if [ "$(sha256sum < "$RPM")" != "$(cat "$CACHE/staged.rpm.sha256" 2>/dev/null)" ]; then
    echo "FAIL: diskler bu paketten hazırlanmamış, önce: scenarios.sh prepare"; exit 1
fi
port=2300
for t in "$@"; do port=$((port + 1)); echo "$t $port"; done |
    xargs -P "${FOXAI_VM_JOBS:-1}" -L 1 bash -c '"$0" --one "$1" "$2" > "$HOME/.cache/foxai-os-vm/$1.txt" 2>&1; echo $? > "$HOME/.cache/foxai-os-vm/$1.rc"' "$0"
rc=0
for t in "$@"; do cat "$CACHE/$t.txt"; [ "$(cat "$CACHE/$t.rc")" = 0 ] || rc=1; done
exit $rc
