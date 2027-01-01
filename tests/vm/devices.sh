#!/usr/bin/env bash
# A new kernel without the driver of a present device, and kernels that the
# signed list holds back. The devices are made up: the VM has none of them.
set -uo pipefail
NAME=devices PORT=2353; . "$(dirname "$0")/lib.sh"
vm load installed; vm start; vm wait
has "aygıtlar listeleniyor" "Virtio network device  [virtio-pci]" "$(in_vm 'foxai-update aygitlar')"
in_vm 'foxai-update aygitlar' | head -12 | sed 's/^/    /'

# Only the running kernel knows this Wi-Fi card and this sound card.
fake 0000:77:00.0 028000 1234 5678; fake 0000:78:00.0 040300 1234 9abc; fake_on
in_vm 'for d in 77 78; do ln -s /sys/bus/pci/drivers/virtio-pci /run/pci/0000:$d:00.0/driver; done'
in_vm 'printf "alias pci:v00001234d00005678sv*sd*bc*sc*i* sahte_wifi\nalias pci:v00001234d00009ABCsv*sd*bc*sc*i* sahte_ses\n" >> /usr/lib/modules/$(uname -r)/modules.alias'
answer="$(in_vm 'foxai-update hazirla 2>&1'; echo "kod $?")"
has "Wi-Fi'siz kalacak güncelleme durduruldu" "sürücüsü yok, güncelleme durduruldu" "$answer"
has "hata kodu verildi" "kod 1" "$answer"
is "hazır güncelleme yok" 0 "$(staged)"
in_vm 'rm -rf /run/pci/0000:77:00.0'
in_vm 'foxai-update hazirla >/dev/null 2>&1'
is "yalnız sessiz kalacak güncelleme hazırlandı" 1 "$(staged)"
has "ses kartı not edildi" "sürücüsü olmayan aygıtlar" "$(in_vm 'foxai-update durum --json' | jq -r '.deployments[].notes[]')"
in_vm 'foxai-update temizle; umount /sys/bus/pci/devices' > /dev/null

# The list is what an earlier, verified fetch left behind.
in_vm 'printf "{\"serial\":999999,\"held\":[{\"kernel\":\"7.3.11-300.fc45\",\"reason\":\"deneme\"}]}" > /var/lib/foxai-update/kernels.json'
in_vm 'foxai-update hazirla 2>&1' | tail -4 | sed 's/^/    /'
is "bekletilen kernel hazırlanmadı" 7.2.11-300.fc45.x86_64 "$(in_vm 'foxai-update durum --json' | jq -r '[.deployments[] | select(.status=="staged")][0].kernel')"
is "önceki durum yazıldı" true "$(in_vm 'foxai-update durum --json' | jq '[.deployments[] | select(.status=="staged")][0].seen | has("sleep") and has("screens")')"
# As if five screens had been connected when it was prepared.
in_vm 'cat /var/lib/foxai-update/state.json' | jq '(.deployments[] | select(.status=="staged") | .seen.screens) = 5' | in_vm 'cat > /run/s.json && cat /run/s.json > /var/lib/foxai-update/state.json'
restart
is "öteki güncellemeler geldi, kernel kaldı" 7.2.11-300.fc45.x86_64 "$(in_vm uname -r)"
is "sistem sağlıklı" 1 "$(in_vm 'foxai-update durum' | grep -c '^\*.*sağlıklı')"
has "eksilen ekran söylendi, sistem geri alınmadı" "Hazırlanırken 5 ekran" "$(in_vm 'foxai-update gecmis')"
finish
