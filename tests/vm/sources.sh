#!/usr/bin/env bash
# Two sources that try to reach into each other: the FoxAI one wants to replace
# Fedora's tree (nothing needs it, so DNF alone would allow that), another one
# offers a newer foxai-update.
set -uo pipefail
NAME=sources PORT=2356; . "$(dirname "$0")/lib.sh"
W="$FOXAI_VM_DIR/rpm"; rm -rf "$W"; mkdir -p "$W/own" "$W/other"
make() { # folder name version extra
    printf 'Name: %s\nVersion: %s\nRelease: 1\nSummary: test\nLicense: MIT\nBuildArch: noarch\n%s\n%%description\ntest\n%%files\n' "$2" "$3" "$4" > "$W/$2.spec"
    rpmbuild --quiet --define "_topdir $W/top" --define "_rpmdir $W/$1" -bb "$W/$2.spec"
}
make own foxai-deneme 2 "Obsoletes: tree"; make other foxai-update 9 ""
T="$HOME/.cache/foxai-os-iso/tools"; CREATEREPO="$(command -v createrepo_c || echo "$T/usr/bin/createrepo_c")"
for r in own other; do LD_LIBRARY_PATH="$T/usr/lib64" "$CREATEREPO" --quiet "$W/$r"; done
make old foxai-deneme 1 ""
vm load installed; vm start; vm wait
kernel="$(in_vm uname -r)"; own="$(in_vm 'rpm -q --qf "%{VERSION}" foxai-update')"
tar -C "$W" -cf - own other old | in_vm 'tar -C /opt -xf -'
in_vm 'dnf5 -y install tree >/dev/null 2>&1; rpm -i --nosignature /opt/old/noarch/foxai-deneme-1-1.noarch.rpm
sed -i "s|^baseurl=.*|baseurl=file:///opt/own|; s|gpgcheck=1|gpgcheck=0|" /etc/yum.repos.d/foxai.repo
printf "[baska]\nname=baska\nbaseurl=file:///opt/other\ngpgcheck=0\n" > /etc/yum.repos.d/baska.repo'
is "deneme paketi kurulu" 1 "$(in_vm "rpm -q --qf %{VERSION} foxai-deneme")"
answer="$(in_vm 'foxai-update hazirla 2>&1'; echo "kod $?")"
has "FoxAI deposu tree'yi kaldıramadı" "başka paketleri kaldırmak istedi (tree)" "$answer"
is "hazır güncelleme yok" 0 "$(staged)"
# Unreachable: Fedora's updates go on.
in_vm 'sed -i "s|^baseurl=.*|baseurl=file:///yok|" /etc/yum.repos.d/foxai.repo; dnf5 clean metadata >/dev/null'
in_vm 'foxai-update hazirla 2>&1' | tail -3 | sed 's/^/    /'
is "FoxAI deposu yokken Fedora güncellemeleri hazır" 1 "$(staged)"
restart
is "sistem sağlıklı" 1 "$(in_vm 'foxai-update durum' | grep -c '^\*.*sağlıklı')"
is "başka depo foxai-update'i değiştiremedi" "$own" "$(in_vm 'rpm -q --qf "%{VERSION}" foxai-update')"
is "Fedora paketleri güncellendi" 1 "$([ "$(in_vm uname -r)" != "$kernel" ] && echo 1 || echo "0 ($kernel)")"
finish
