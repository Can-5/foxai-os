# FoxAI OS Rolling Release KDE Live ISO Kickstart
# Fedora tabanlı rolling release, SELinux enforcing, gizlilik odaklı
# RPM/dnf paket yöneticisi

lang en_US.UTF-8
keyboard us
timezone UTC
rootpw --lock
firewall --service=ssh
bootloader --location=mbr --append="console=tty0 quiet splash rhgb"
clearpart --all --initlabel --drives=vda
part / --size=20480 --grow --ondisk=vda

url --url="https://dl.fedoraproject.org/pub/fedora/linux/releases/45/Everything/x86_64/os/"
network --bootproto=dhcp --activate

%packages
@^kde-plasma-desktop
@core
dracut-live
grub2-pc-modules
policycoreutils
# i686 exclude'leri tek tek (wildcard yok)
-i686-libstdc++
-i686-glibc
-i686-nss-softokn-freebl
-i686-nspr
-i686-libgcc
-i686-zlib
-i686-sqlite
-i686-bzip2-libs
foxai-release
foxai-release-identity
# FoxAI branding
foxai-branding-wallpapers
foxai-branding-icons
foxai-branding-boot
%end

%post
useradd -m -s /bin/bash liveuser
passwd -d liveuser
mkdir -p /etc/sddm.conf.d
cat > /etc/sddm.conf.d/autologin.conf <<'EOF'
[Autologin]
User=liveuser
Session=plasma
EOF
# FoxGuard hardening script (embedded in ISO)
cat > /usr/local/bin/foxguard-hardening.sh <<'FOXEOF'
#!/usr/bin/env bash
# FoxGuard system hardening for FoxAI OS (Fedora Rolling)
# Apply on first boot or via systemd unit.
set -euo pipefail

# SELinux enforcing
if command -v setenforce >/dev/null 2>&1; then
    setenforce 1 || true
fi
sed -i 's/^SELINUX=.*/SELINUX=enforcing/' /etc/selinux/config 2>/dev/null || true

# Firewalld default-deny (only SSH + established)
if systemctl is-active --quiet firewalld 2>/dev/null; then
    firewall-cmd --set-default-zone=drop >/dev/null 2>&1 || true
    firewall-cmd --permanent --zone=drop --add-service=ssh >/dev/null 2>&1 || true
    firewall-cmd --reload >/dev/null 2>&1 || true
fi

# Disable telemetry services
for svc in fedora-third-party telemetry fstrim.timer; do
    systemctl disable --now "$svc" 2>/dev/null || true
done

# Kernel hardening sysctl
cat >/etc/sysctl.d/99-foxguard.conf <<'EOF'
kernel.kptr_restrict=2
kernel.dmesg_restrict=1
kernel.unprivileged_bpf_disabled=1
net.ipv4.tcp_syncookies=1
net.ipv4.conf.all.rp_filter=1
net.ipv4.conf.default.rp_filter=1
EOF
sysctl --system >/dev/null 2>&1 || true

echo "FoxGuard hardening applied."
FOXEOF
chmod +x /usr/local/bin/foxguard-hardening.sh

# FoxAI branding varlıklarını kur
mkdir -p /usr/share/backgrounds/foxai
mkdir -p /usr/share/icons/foxai
mkdir -p /usr/share/plymouth/themes/foxai
cp /usr/share/foxai-branding/wallpapers/foxai-default.svg /usr/share/backgrounds/foxai/ 2>/dev/null || true
cp /usr/share/foxai-branding/wallpapers/foxai-dark.svg /usr/share/backgrounds/foxai/ 2>/dev/null || true
cp -r /usr/share/foxai-branding/icons/foxai/* /usr/share/icons/foxai/ 2>/dev/null || true
cp -r /usr/share/foxai-branding/plymouth/foxai/* /usr/share/plymouth/themes/foxai/ 2>/dev/null || true
setenforce 1 2>/dev/null || true

# sddm devre dışı (plasmalogin alias çakışması)
systemctl disable sddm 2>/dev/null || true
%end

shutdown