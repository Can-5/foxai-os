#!/usr/bin/env bash
# What FoxAI Privacy changes for all users: DNS, Wi-Fi address, name.
# Starts from the saved disk "installed" and puts the current packages on it.
set -uo pipefail
NAME=privacy PORT=2340
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"
R="${FOXAI_RPMS:-$HERE/../../rust/target/rpm}"
new() { ls -t "$R/$1"-[0-9]*.rpm | head -1; }
set_to() { in_vm "foxai-update gizlilik $1 2>&1; echo kod \$?"; }
chosen() { in_vm "foxai-update gizlilik | sed -n 's/^\* //p' | xargs"; }
resolves() { in_vm 'resolvectl --cache=no query fedoraproject.org >/dev/null 2>&1; echo $?'; }

vm load installed; vm start; vm wait
in_vm "rm -f foxai-*.rpm"
vm put "$(new foxai-release)" "$(new foxai-update)"
in_vm 'dnf5 -y remove foxai-update >/dev/null 2>&1; dnf5 -y install ./foxai-*.rpm tcpdump bind-utils 2>&1 | tail -2; useradd -m ali'
is "denenen sürüm kuruldu" "$(rpm -qp --qf "%{VERSION}" "$(new foxai-update)" 2>/dev/null)" "$(in_vm "rpm -q --qf '%{VERSION}' foxai-update")"
[ "$FAILED" = 0 ] || finish
before="$(in_vm 'find /etc/systemd/resolved.conf.d /etc/NetworkManager/conf.d -type f 2>/dev/null')"
is "başta hiçbir şey değişik değil" "dns-ag adres-ag ad-goster" "$(chosen)"

# Encrypted names: nothing in the clear leaves the computer.
has "sunucu seçildi" "kod 0" "$(set_to dns-quad9)"
is "adlar çözülüyor" 0 "$(resolves)"
in_vm 'systemd-run --quiet --unit=dinle tcpdump -lnni any "port 53 or port 853" and not host 127.0.0.53 and not host 127.0.0.54; sleep 2
for n in example.com kernel.org gnu.org; do resolvectl --cache=no query $n >/dev/null; done; sleep 2; systemctl stop dinle'
log="$(in_vm 'journalctl -q -u dinle -o cat | grep " IP6* "')"
is "sorgular şifreli gidiyor" var "$(grep -q '\.853' <<< "$log" && echo var || echo yok)"
is "açık sorgu gitmiyor" "" "$(grep -E '\.53[: ]' <<< "$log")"
is "seçim görünüyor" "dns-quad9 adres-ag ad-goster" "$(chosen)"

# A network that blocks it: back to what worked, with the reason.
in_vm 'nft add table inet engel; nft add chain inet engel o "{ type filter hook output priority 0; }"; nft add rule inet engel o tcp dport 853 reject'
answer="$(set_to dns-mullvad)"
has "yanıt vermeyen sunucu söyleniyor" "önceki ayara dönüldü" "$answer"
has "hata kodu var" "kod 1" "$answer"
is "eski seçim duruyor" "dns-quad9 adres-ag ad-goster" "$(chosen)"
has "şifresiz ayara dönülebiliyor" "kod 0" "$(set_to dns-ag)"
is "engelli ağda adlar yine çözülüyor" 0 "$(resolves)"
in_vm 'nft delete table inet engel'

# The name in the request for an address.
name_sent() { in_vm 'systemd-run --quiet --unit=dhcp$$ tcpdump -lvnni any udp port 67; sleep 2; d=$(nmcli -g DEVICE,TYPE device | sed -n "s/:ethernet$//p" | head -1); nmcli device down $d >/dev/null; nmcli device up $d >/dev/null; sleep 2; systemctl stop dhcp$$; journalctl -q -u dhcp$$ -o cat | grep -c gizli-tilki'; }
in_vm 'hostnamectl hostname gizli-tilki'
is "ad başta gönderiliyor" var "$([ "$(name_sent)" -gt 0 ] && echo var || echo yok)"
has "ad gizlendi" "kod 0" "$(set_to ad-gizle)"
is "ad artık gönderilmiyor" 0 "$(name_sent)"
has "adres her seferinde yeni" "kod 0" "$(set_to adres-yeni)"
is "ağ yöneticisi ayarı okudu" 1 "$(in_vm 'NetworkManager --print-config | grep -c "wifi.cloned-mac-address=random"')"
is "iki ayar birlikte duruyor" "dns-ag adres-yeni ad-gizle" "$(chosen)"

# What the network sees twice. There is no radio, so the same lines serve the cable.
in_vm 'f=/etc/NetworkManager/conf.d; sed "s/type:wifi/type:ethernet/;s/^wifi\./ethernet./" $f/60-foxai-privacy.conf > $f/61-kablo.conf; nmcli general reload conf'
# Inside the machine and on its own: a new address ends the connection of this test.
in_vm 'cat > /root/seen.sh' <<'IN'
d=$(nmcli -g DEVICE,TYPE device | sed -n "s/:ethernet$//p" | head -1); c=$(nmcli -g GENERAL.CONNECTION device show "$d")
for n in 1 2; do nmcli connection down "$c"; nmcli connection up "$c"; sleep 3
{ ip -o link show "$d" | grep -o "ether [0-9a-f:]*"; ip -o -6 addr show dev "$d" scope link | grep -o "fe80[^/]*"; } > /root/seen$n; done
rm /etc/NetworkManager/conf.d/61-kablo.conf; nmcli general reload conf; nmcli connection down "$c"; nmcli connection up "$c"; systemctl reboot
IN
in_vm 'systemd-run --quiet bash /root/seen.sh'; sleep 25; vm wait 90
one="$(in_vm cat /root/seen1)"; two="$(in_vm cat /root/seen2)"
is "iki bağlantıda da iki adres var" "2 2" "$(wc -l <<< "$one") $(wc -l <<< "$two")"
is "ikinci bağlantıda hiçbiri aynı değil" "" "$(comm -12 <(sort <<< "$one") <(sort <<< "$two"))"

# Bad words and people without rights.
for bad in "dns-kotu" "'../../etc/x'" "'dns-ag dns-quad9'" "--help"; do has "geçersiz seçenek: $bad" "kod 1" "$(in_vm "foxai-update gizlilik $bad >/dev/null 2>&1; [ \$? = 0 ] && echo kod 0 || echo kod 1")"; done
is "parolasız kullanıcı servise yaptıramıyor" 1 "$(in_vm 'runuser -u ali -- busctl call org.foxai.Update1 /org/foxai/Update1 org.foxai.Update1 SetPrivacy s dns-cloudflare 2>&1 | grep -ciE "denied|authoriz|yetki"')"
is "doğrudan da yapamıyor" yok "$(in_vm 'runuser -u ali -- foxai-update gizlilik dns-cloudflare >/dev/null 2>&1 && echo oldu || echo yok')"
is "ayar değişmedi" "dns-ag adres-yeni ad-gizle" "$(chosen)"

set_to adres-ag >/dev/null; set_to ad-goster >/dev/null
is "hepsi geri alınınca dosya kalmıyor" "$before" "$(in_vm 'find /etc/systemd/resolved.conf.d /etc/NetworkManager/conf.d -type f 2>/dev/null')"
is "SELinux engeli yok" 0 "$(in_vm 'ausearch --input-logs -m avc -ts boot 2>/dev/null | grep -c foxai')"
finish
