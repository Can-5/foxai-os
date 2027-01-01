#!/usr/bin/env bash
# The history of /home and the tidying of the system, in one VM.
# Starts from the saved disk "installed" and puts the current packages on it.
set -uo pipefail
NAME=history PORT=2330
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"
R="${FOXAI_RPMS:-$HERE/../../rust/target/rpm}"
new() { ls -t "$R/$1"-[0-9]*.rpm | head -1; }
count() { in_vm 'foxai-update dosyalar | grep -c /home/.foxai-gecmis/'; }
H=/home/.foxai-gecmis

vm load installed; vm start; vm wait
vm put "$(new foxai-release)" "$(new foxai-update)" "$(new foxai-backup)" "$(new foxai-storage)"
in_vm 'dnf5 -y remove foxai-update >/dev/null 2>&1; dnf5 -y install ./foxai-*.rpm 2>&1 | tail -2; useradd -m ali; useradd -m veli'
is "restic birlikte geldi" 0 "$(in_vm 'restic version >/dev/null; echo $?')"
is "zamanlayıcı etkin ve çalışıyor" "enabled active" "$(in_vm 'echo $(systemctl is-enabled foxai-history.timer) $(systemctl is-active foxai-history.timer)')"
in_vm "rm -rf /x; for i in \$(foxai-update dosyalar | awk '/gecmis/{print \$1}'); do foxai-update dosyalar sil \$i; done" >/dev/null
in_vm "runuser -u ali -- sh -c 'mkdir -m 700 ~/Belgeler; echo ilk > ~/Belgeler/a.txt; chmod 700 ~'"
in_vm 'systemctl start foxai-history.service'
is "servis bir kayıt aldı" 1 "$(count)"
M="$(in_vm "ls $H")"
is "kayıt salt okunur" 1 "$(in_vm "btrfs property get $H/$M ro" | grep -c true)"
in_vm 'rm -r /home/ali/Belgeler'
is "silinen dosya sahibine görünüyor" ilk "$(in_vm "runuser -u ali -- cat $H/$M/ali/Belgeler/a.txt")"
is "başka kullanıcıya görünmüyor" yok "$(in_vm "runuser -u veli -- cat $H/$M/ali/Belgeler/a.txt 2>/dev/null || echo yok")"
is "kimse kayıt klasörüne yazamıyor" yok "$(in_vm "runuser -u ali -- mkdir $H/1 2>/dev/null || echo yok")"
is "sahibi geri getirebiliyor" ilk "$(in_vm "runuser -u ali -- cp -a --reflink=auto --update=none-fail -T -- $H/$M/ali/Belgeler /home/ali/Belgeler; cat /home/ali/Belgeler/a.txt")"
is "kayıt kendinden öncekileri içermiyor" 0 "$(in_vm "foxai-update dosyalar al >/dev/null; find $H/\$(ls $H | tail -1)/.foxai-gecmis -type f | wc -l")"

# Three months of daily snapshots.
in_vm "now=\$(date +%s); for d in \$(seq 1 90); do btrfs -q subvolume snapshot -r /home $H/\$((now - d * 86400)); done; mkdir $H/benim; foxai-update dosyalar al" >/dev/null
n="$(count)"; is "eskiler seyreltildi ($n kayıt)" 1 "$([ "$n" -ge 10 ] && [ "$n" -le 40 ]; echo $((1 - $?)))"
is "başkasının klasörü duruyor" 0 "$(in_vm "test -d $H/benim; echo \$?")"
is "var olmayan kayıt silinemiyor" 1 "$(in_vm 'foxai-update dosyalar sil 5 >/dev/null 2>&1; echo $?')"
for bad in ../../home 01 -- '*'; do
    is "geçersiz ad reddedildi: $bad" 1 "$(in_vm "foxai-update dosyalar sil '$bad' >/dev/null 2>&1; echo \$?")"
done
is "yetkisiz kullanıcı silemiyor" 1 "$(in_vm 'runuser -u ali -- foxai-update dosyalar sil hepsi >/dev/null 2>&1; echo $?')"

in_vm 'foxai-update dosyalar kapat' >/dev/null; before="$(count)"
in_vm 'systemctl start foxai-history.service'
is "kapalıyken kayıt alınmıyor" "$before" "$(count)"
in_vm "btrfs -q subvolume snapshot -r /home $H/\$((\$(date +%s) - 60 * 86400))"
in_vm foxai-update dosyalar otomatik >/dev/null
is "kapalıyken de eskiyen kayıt gidiyor" "$before" "$(count)"
in_vm 'foxai-update dosyalar ac' >/dev/null

# A clock that is wrong for one start.
before="$(count)"
in_vm 'systemctl stop chronyd; timedatectl set-ntp false; date -s "+40 days" >/dev/null; foxai-update dosyalar otomatik; date -s "-40 days" >/dev/null; foxai-update dosyalar otomatik' >/dev/null 2>&1
is "yanlış saat geçmişi silmiyor ($before -> $(count))" 1 "$([ "$(count)" -ge "$before" ]; echo $((1 - $?)))"
is "gelecekten gelen kayıt not edildi" 1 "$(in_vm "ls -A $H | grep -c gelecek")"

# A deleted large file must not keep the disk full.
fill() { in_vm "free=\$(df --output=avail -B1M /home | tail -1); fallocate -l \$((free - $1))M /home/ali/buyuk; btrfs filesystem sync /home"; }
in_vm 'foxai-update dosyalar sil hepsi' >/dev/null
in_vm "for s in 9000 5000; do btrfs -q subvolume snapshot -r /home $H/\$((\$(date +%s) - s)); done"; fill 2000
in_vm foxai-update dosyalar al >/dev/null
is "istekle alınan kayıt yer için silmiyor" 3 "$(in_vm "ls $H | grep -c ^1")"
in_vm foxai-update dosyalar otomatik >/dev/null
is "dolu diskte en yeni kayıt kalıyor" 1 "$(in_vm "ls $H | grep -c ^1")"
is "servis yine de hatasız" success "$(in_vm 'systemctl start foxai-history.service; systemctl show -P Result foxai-history.service')"
in_vm 'rm /home/ali/buyuk; foxai-update dosyalar sil hepsi; btrfs filesystem sync /home; btrfs subvolume sync /home; btrfs filesystem sync /home; df -BM /home | tail -1' | tail -1; fill 4000
is "büyük dosya yerinde" 0 "$(in_vm 'test -s /home/ali/buyuk; echo $?')"
in_vm "for s in 9000 5000; do btrfs -q subvolume snapshot -r /home $H/\$((\$(date +%s) - s)); done; rm /home/ali/buyuk; btrfs filesystem sync /home"
is "silinen büyük dosya kayıtlarda yer tutuyor" 1 "$(in_vm 'test $(df --output=avail -B1M /home | tail -1) -lt 5000; echo $((1 - $?))')"
has "dar diskte yeni kayıt alındı" "Kayıt alındı" "$(in_vm foxai-update dosyalar otomatik)"
in_vm 'btrfs subvolume sync /home' >/dev/null
is "yer için eski kayıtlar gitti, yenisi kaldı" "1 1" "$(in_vm "test \$(df --output=avail -B1M /home | tail -1) -ge 5120; echo \$((1 - \$?)) \$(ls $H | grep -c ^1)")"

# What the system can do without.
in_vm 'mkdir -p /var/cache/libdnf5/deneme-1/packages /var/lib/systemd/coredump; head -c 5M /dev/urandom > /var/cache/libdnf5/deneme-1/packages/a.rpm; head -c 3M /dev/urandom > /var/lib/systemd/coredump/core.x; echo önemli > /var/lib/ornek'
has "boyutlar herkese açık" "paketler" "$(in_vm 'runuser -u ali -- foxai-update yer-ac')"
in_vm 'foxai-update yer-ac paketler; foxai-update yer-ac cokme; foxai-update yer-ac gunluk' | sed 's/^/    /'
is "paketler ve çökmeler silindi" 0 "$(in_vm 'find /var/cache/libdnf5/*/packages /var/lib/systemd/coredump -type f | wc -l')"
is "günlük okunuyor" 0 "$(in_vm 'journalctl -n 1 >/dev/null; echo $?')"
is "bilinmeyen temizlik reddedildi" 1 "$(in_vm 'foxai-update yer-ac /var/lib >/dev/null 2>&1; echo $?')"
is "depo listeleri duruyor" 0 "$(in_vm 'ls /var/cache/libdnf5/*/repodata/repomd.xml >/dev/null 2>&1; echo $?')"
is "paketler kaldırılınca zamanlayıcı da gitti" inactive "$(in_vm 'dnf5 -y remove foxai-backup >/dev/null 2>&1; systemctl is-active foxai-history.timer')"
is "SELinux reddi yok" 0 "$(in_vm 'ausearch --input-logs -m avc -ts boot 2>/dev/null | grep -c foxai')"
finish
