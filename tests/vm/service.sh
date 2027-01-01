#!/usr/bin/env bash
# The D-Bus service, its rights and the automatic mode, in one VM.
# Starts from the saved disk "installed" and puts the current package on it.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export FOXAI_VM_DIR="$HOME/.cache/foxai-os-vm/s-service" FOXAI_VM_PORT=2320 FOXAI_VM_MB=1536
RPM="$(ls -t "$HERE"/../../rust/target/rpm/foxai-update-*.rpm | head -1)"
RELEASE="$(ls -t "$HERE"/../../rust/target/rpm/foxai-release-*.rpm | head -1)"
mkdir -p "$FOXAI_VM_DIR"; FAILED=0
vm() { "$HERE/vm.sh" "$@"; }
in_vm() { vm ssh "$@"; }
is() { if [ "$2" = "$3" ]; then echo "  PASS: $1"; else echo "  FAIL: $1 (beklenen '$2', gelen '$3')"; FAILED=1; fi; }
has() { case "$3" in *"$2"*) echo "  PASS: $1";; *) echo "  FAIL: $1 ('$2' yok: $3)"; FAILED=1;; esac; }
CALL='busctl call org.foxai.Update1 /org/foxai/Update1 org.foxai.Update1'
trap 'vm kill' EXIT
# The service does one thing at a time and refuses the next: wait until it is free.
free='sleep 0.3; for _ in $(seq 100); do busctl get-property org.foxai.Update1 /org/foxai/Update1 org.foxai.Update1 Working | grep -q false && break; sleep 0.2; done'

vm load installed; vm start; vm wait
vm put "$RPM" "$RELEASE"; in_vm 'dnf5 -y remove foxai-update >/dev/null 2>&1; dnf5 -y install ./foxai-*.rpm >/dev/null 2>&1; systemctl daemon-reload; useradd -m misafir'
is "zamanlayıcı etkin" enabled "$(in_vm systemctl is-enabled foxai-update-auto.timer)"
is "servis boşta çalışmıyor" inactive "$(in_vm systemctl is-active foxai-updated)"
has "rapor herkese açık" '\"kernel\":\"7.2.11' "$(in_vm "runuser -u misafir -- $CALL GetReport" 2>&1)"
is "çağrılınca başladı" active "$(in_vm systemctl is-active foxai-updated)"
in_vm "awk '/VmRSS|RssAnon/{print \"  \"\$0}' /proc/\$(pidof foxai-updated)/status"
for m in 'Prepare b false' 'Rollback s 1' 'SetChannel s testing' 'SetMode s kapali' 'Pause u 5' 'Clean' 'Check' 'SetDriver s nvidia' 'EnrollKey' 'Protect s ssh' 'TakeMoment' 'ForgetMoment t 0' 'KeepHistory b false' 'Tidy s paketler'; do
    has "yetkisiz kullanıcı: $m" "Access denied" "$(in_vm "runuser -u misafir -- $CALL $m" 2>&1)"
done
is "yetkisiz çağrı bir şey değiştirmedi" "stable bildir" "$(in_vm "foxai-update durum --json" | jq -r '.channel + " " + (.policy.mode | sub("notify";"bildir"))')"
has "seçenek gibi görünen ad reddedildi" "Geçersiz" "$(in_vm "$CALL Rollback s -- '--json'" 2>&1)"
has "bilinmeyen kanal reddedildi" "kanal yok" "$(in_vm "$CALL SetChannel s 'x; reboot'" 2>&1)"
has "bilinmeyen temizlik reddedildi" "temizlik yok" "$(in_vm "$CALL Tidy s /var" 2>&1)"
in_vm "$CALL TakeMoment; $free; $CALL KeepHistory b false; $free"
has "servis üzerinden kayıt alındı ve kapatıldı" "kapalı 1" "$(in_vm 'foxai-update dosyalar | tr "\n" " " | sed "s/ [0-9]\{9,\}.*/ 1/"')"
in_vm "$CALL ForgetMoment t 0; $free"; is "servis üzerinden silindi" 0 "$(in_vm 'ls /home/.foxai-gecmis | wc -l')"
in_vm "$CALL SetChannel s testing; $free; $CALL Pause u 3; $free"
is "yönetici kanalı değiştirdi" testing "$(in_vm "foxai-update durum --json" | jq -r .channel)"
is "duraklatıldı" "Otomatik güncelleme kapalı ya da duraklatılmış" "$(in_vm foxai-update otomatik)"
in_vm "foxai-update kanal stable; foxai-update duraklat 0" >/dev/null
is "aşırı duraklatma reddedildi" 1 "$(in_vm 'foxai-update duraklat 400 >/dev/null 2>&1; echo $?')"
in_vm 'cp /usr/bin/sleep /tmp/wineserver; (/tmp/wineserver 20 >/dev/null 2>&1 &)'
is "oyunda ertelendi" "Ertelendi: Oyun çalışıyor" "$(in_vm foxai-update otomatik)"
in_vm 'pkill wineserver; foxai-update otomatik' | sed 's/^/  /'
is "bekleyen kernel depodan" true "$(in_vm "foxai-update durum --json" | jq '.available | .checked > 0 and (.kernel_new | startswith("7.3."))')"
in_vm "foxai-update durum --json" | jq -r '.available | "  Fedora: \(.fedora|length), güvenlik: \([.fedora[]|select(.security)]|length), FoxAI: \(.foxai|length)"'
# notify-send is replaced by a recorder: this machine has no desktop.
in_vm 'mkdir -p /tmp/b; printf "#!/bin/sh\necho \"\$@\" >> /tmp/b/said\n" > /tmp/b/notify-send; chmod -R a+rwx /tmp/b'
for _ in 1 2; do in_vm "runuser -u misafir -- env HOME=/home/misafir PATH=/tmp/b:/usr/bin foxai-update bildir"; done
is "haber bir kez verildi" 1 "$(in_vm 'wc -l < /tmp/b/said')"
has "haber güvenlik güncellemesini söylüyor" "Güvenlik güncellemeleri var" "$(in_vm cat /tmp/b/said)"
# Leaks: what 400 questions leave behind, after the first ones have warmed it up.
memory() { in_vm "awk '/RssAnon/{print \$2}' /proc/\$(pidof foxai-updated)/status"; }
ask() { in_vm "for _ in \$(seq $1); do $CALL GetReport >/dev/null; done"; }
ask 50; before="$(memory)"; ask 400; after="$(memory)"
echo "  servis belleği: $before kB, 400 sorudan sonra $after kB"
is "servis bellek sızdırmıyor" 1 "$(( before > 0 && after - before < 512 ))"
has "kernel.org okundu" '7.' "$(in_vm "foxai-update durum --json" | jq -r '.upstream.stable')"
has "eski serinin desteği bittiği söyleniyor" "artık desteklemiyor" "$(in_vm foxai-update durum)"
in_vm 'foxai-update kip guvenlik' >/dev/null
is "güvenlik kipi kaydedildi" security "$(in_vm "foxai-update durum --json" | jq -r .policy.mode)"
in_vm 'foxai-update kip bildir' >/dev/null
sleep 62; is "servis kendiliğinden kapandı" inactive "$(in_vm systemctl is-active foxai-updated)"
is "servis hatasız kapandı" success "$(in_vm systemctl show -P Result foxai-updated)"
[ "$FAILED" = 0 ] && echo "== servis: GEÇTİ" || echo "== servis: KALDI"; exit "$FAILED"
