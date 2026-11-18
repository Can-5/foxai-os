# FoxAI OS Rolling Release KDE Live ISO Kickstand
# Fedora tabanlı rolling release, SELinux enforcing, gizlilik odaklı
# RPM/dnf paket yöneticisi

lang en_US.UTF-8
keyboard us
timezone UTC
auth --enableshadow --passalgo=sha512
selinux --enforcing
rootpw --lock
firewall --service=ssh
bootloader --location=mbr --append="console=tty0 quiet splash rhgb"
clearpart --all --initlabel
autopart

%packages
@^kde-plasma-desktop
@core
grub2-pc-modules
policycoreutils
%exclude i686-glibc
%exclude i686-libgcc
%exclude i686-libstdc++
%exclude i686-zlib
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
systemctl disable sddm 2>/dev/null || true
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
%end
