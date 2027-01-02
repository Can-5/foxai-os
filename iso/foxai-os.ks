# FoxAI OS installer. Language, disk, user and time zone are left out on
# purpose: the installer asks for them. No disk is touched without a choice.
graphical
url --metalink=https://mirrors.fedoraproject.org/metalink?repo=fedora-45&arch=x86_64
# Not "updates": the installer has a disabled repository of that name, and
# would change its address without switching it on.
repo --name=fedora-updates --metalink=https://mirrors.fedoraproject.org/metalink?repo=updates-released-f45&arch=x86_64
repo --name=foxai --baseurl=file:///run/install/repo/foxai

%packages
@^kde-desktop-environment
foxai-release
foxai-branding
foxai-update
foxai-hello
foxai-driver
foxai-security
foxai-backup
foxai-storage
foxai-style
foxai-privacy
foxai-time
foxai-welcome
foxai-shell
foxai-store
# Evrak, Tutanak, Buyur and the others. It recommends them, so each can go.
foxai-apps
# Fedora's name and pictures belong to Fedora.
-fedora-logos
generic-logos
# System packages come through FoxAI Hello only. Discover keeps Flatpak apps.
-plasma-discover-packagekit
-plasma-discover-offline-updates
-plasma-discover-notifier
# It can change the running system behind the update's back.
-PackageKit
-PackageKit-command-not-found
# FoxAI Welcome greets instead; this one took 500 MB at first start.
-plasma-welcome
-plasma-welcome-fedora
# The same power profiles as tuned with its bridge, in 2 MB instead of 42.
power-profiles-daemon
-tuned
-tuned-ppd
# Crash reports for Fedora's developers, who cannot do anything with ours.
-abrt*
-gnome-abrt
# Lets old X11 programs record Wayland windows. It ran all the time for that;
# "dnf install xwaylandvideobridge" brings it back.
-xwaylandvideobridge
# The journal already keeps these messages.
-rsyslog
-mcelog
# The mail suite keeps a MySQL server and a dozen agents running for each user,
# also for those who never open it: 600 MB measured. It can be installed later.
-akonadi-server
-akonadi-server-mysql
-mariadb-server
-kmail
-kontact
-korganizer
-kaddressbook
-akregator
-kleopatra
-kdepim-addons
-kdepim-runtime
-pim-data-exporter
-pim-sieve-editor
-kmail-account-wizard
-akonadi-import-wizard
-grantlee-editor
# Large and seldom needed. FoxAI Welcome and "foxai-update parca" bring the
# office programs back in one step, the store has the others.
-libreoffice*
-java-*
-digikam*
-k3b*
-krdc*
-krfb*
-kolourpaint*
-kmines
-kmahjongg
-kpat
-neochat
-elisa-player
-kamoso
# Shifts between old maps of single countries, 800 MB of them.
-proj-data-*
-plasma-workspace-wallpapers
# Containers belong to the set for programmers.
-podman*
-toolbox
-skopeo
-buildah
-qemu-user-static*
-python3-botocore
# Writing Chinese, Japanese and Korean needs dictionaries of 400 MB. Who writes
# them installs the one for the language; reading them works as before.
-ibus-libpinyin
-ibus-anthy*
-ibus-chewing
-ibus-hangul
-ibus-m17n
-ibus-table*
-ibus-typing-booster
# The image has to start every computer and open every kind of disk, so it has
# the tools the installer would otherwise pick.
grub2-efi-x64
grub2-pc
grub2-tools-extra
shim-x64
efibootmgr
btrfs-progs
cryptsetup
dosfstools
e2fsprogs
lvm2
xfsprogs
%end

%post --nochroot
# What was answered on the Dynamic Island page. Without a page, in text mode,
# the start board alone is on.
mkdir -p /mnt/sysroot/etc/foxai
[ -s /run/foxai/masaustu ] || { mkdir -p /run/foxai; echo pano=true > /run/foxai/masaustu; }
install -m 0644 /run/foxai/masaustu /mnt/sysroot/etc/foxai/masaustu
%end

%post
# The first-start assistant is for computers sold without a user.
if getent passwd | awk -F: "\$3 >= 1000 && \$3 < 60000 {found=1} END {exit !found}"; then
    touch /etc/plasma-setup-done
fi
[ ! -d /etc/foxai ] || restorecon -R /etc/foxai
%end
