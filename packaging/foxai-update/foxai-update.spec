%global debug_package %{nil}

Name:           foxai-update
Version:        0.6.0
Release:        1%{?dist}
Summary:        Atomic system updates with automatic return for FoxAI OS
License:        MIT
URL:            https://github.com/Can-5/foxai-os
Source0:        %{name}-%{version}.tar.gz
ExclusiveArch:  x86_64

BuildRequires:  cargo
BuildRequires:  systemd-rpm-macros
Requires:       btrfs-progs dnf5 dracut grub2-tools util-linux policycoreutils
Requires:       dbus-common polkit openssl mokutil
# Names of devices; the signed list of tested kernels; signing kernels and
# drivers with this computer's own key.
Requires:       hwdata kmod curl gnupg2 sbsigntools
Requires:       foxai-release >= 45-3
%{?systemd_requires}

%description
Prepares updates with DNF5 in a Btrfs copy of the system, tries the result for
one boot and keeps it only when it is healthy.

%package -n foxai-hello
Summary:        Window for FoxAI OS updates, history and resource use
Requires:       %{name}%{?_isa} = %{version}-%{release}
Requires:       google-noto-sans-fonts libglvnd-egl libxkbcommon libnotify hicolor-icon-theme xdg-utils xdg-user-dirs
# Brings them to installations from before 0.3.0 as well.
Recommends:     foxai-backup foxai-storage foxai-style foxai-privacy foxai-time foxai-welcome

%description -n foxai-hello
Shows what runs, what is waiting and what you can return to, and asks the
update service to do it.

%package -n foxai-driver
Summary:        Window for the devices of this computer and their drivers
Requires:       %{name}%{?_isa} = %{version}-%{release}
Requires:       google-noto-sans-fonts libglvnd-egl libxkbcommon hicolor-icon-theme

%description -n foxai-driver
Shows which driver runs each device, installs NVIDIA's driver as a system
update that can be undone, and sets up its key for Secure Boot.

%package -n foxai-security
Summary:        Window for firewall, Secure Boot and open ports
Requires:       %{name}%{?_isa} = %{version}-%{release}
Requires:       google-noto-sans-fonts libglvnd-egl libxkbcommon hicolor-icon-theme
Recommends:     firewalld

%description -n foxai-security
Shows what protects this computer and which programs the network can reach.

%package -n foxai-backup
Summary:        Earlier versions of your files, and encrypted backups
Requires:       %{name}%{?_isa} = %{version}-%{release}
Requires:       google-noto-sans-fonts libglvnd-egl libxkbcommon hicolor-icon-theme
Requires:       btrfs-progs coreutils restic xdg-utils

%description -n foxai-backup
Records the home folders every hour, shows what was deleted or changed and
brings it back. Makes encrypted backups on a removable disk with restic.

%package -n foxai-storage
Summary:        Shows what fills the disk and removes what can go
Requires:       %{name}%{?_isa} = %{version}-%{release}
Requires:       google-noto-sans-fonts libglvnd-egl libxkbcommon hicolor-icon-theme
Requires:       glib2 xdg-utils

%description -n foxai-storage
Measures folders, and empties trash, caches, old systems and logs when asked.

%package -n foxai-style
Summary:        Theme, colours, wallpaper, dock and windows in one place
Requires:       %{name}%{?_isa} = %{version}-%{release}
Requires:       google-noto-sans-fonts libglvnd-egl libxkbcommon hicolor-icon-theme
Requires:       plasma-workspace kf6-kconfig foxai-branding >= 45-4
Recommends:     foxai-shell

%description -n foxai-style
Changes the look of Plasma with its own tools, draws wallpapers in the chosen
colour and keeps whole looks under a name.

%package -n foxai-privacy
Summary:        Who listens, what is remembered and what networks learn
Requires:       %{name}%{?_isa} = %{version}-%{release}
Requires:       google-noto-sans-fonts libglvnd-egl libxkbcommon hicolor-icon-theme
Requires:       pipewire-utils plasma-workspace kf6-kconfig sqlite glib2

%description -n foxai-privacy
Shows programs that use camera and microphone, clears recent files and the
clipboard, encrypts DNS, limits Flatpak programs and takes the place out of
photos.

%package -n foxai-time
Summary:        How long each program was used
Requires:       %{name}%{?_isa} = %{version}-%{release}
Requires:       google-noto-sans-fonts libglvnd-egl libxkbcommon hicolor-icon-theme
Requires:       foxai-shell

%description -n foxai-time
Off until it is switched on. Keeps only the name of the program and the time,
on this computer, for 30 days.

%package -n foxai-welcome
Summary:        First steps after the first sign-in
Requires:       %{name}%{?_isa} = %{version}-%{release}
Requires:       google-noto-sans-fonts libglvnd-egl libxkbcommon hicolor-icon-theme
Requires:       plasma-workspace kf6-kconfig foxai-branding >= 45-4

%description -n foxai-welcome
Four short pages about look, privacy and where things are.

%package -n foxai-shell
Summary:        Dock and application launcher for KDE Plasma
Requires:       google-noto-sans-fonts libxkbcommon hicolor-icon-theme breeze-icon-theme
Requires:       kwin-wayland plasma-workspace foxai-branding libnotify

%description -n foxai-shell
A dock with pinned and running programs and a launcher with search. Plasma
keeps the wallpaper, the notifications and the system tray.

%prep
%autosetup

%build
cargo build --release --offline --locked

%check
cargo test --release --offline --locked

%install
for program in foxai-update foxai-updated foxai-hello foxai-driver foxai-security foxai-backup foxai-storage \
    foxai-style foxai-privacy foxai-time foxai-welcome foxai-shell; do
    install -Dm0755 -t %{buildroot}%{_bindir} ${CARGO_TARGET_DIR:-target}/release/$program
done
install -Dm0644 -t %{buildroot}%{_datadir}/applications desktop/org.foxai.*.desktop
install -Dm0644 -t %{buildroot}%{_datadir}/icons/hicolor/scalable/apps desktop/*.svg
install -Dm0644 -t %{buildroot}%{_datadir}/kio/servicemenus servicemenus/*.desktop
install -Dm0644 -t %{buildroot}%{_sysconfdir}/xdg/autostart autostart/*.desktop
install -Dm0644 -t %{buildroot}%{_datadir}/kglobalaccel desktop/foxai-launcher.desktop
install -Dm0644 -t %{buildroot}%{_datadir}/plasma/shells/org.kde.plasma.desktop/contents/updates plasma/foxai-shell-layout.js
install -Dm0644 -t %{buildroot}%{_userunitdir} systemd/user/*
install -d %{buildroot}%{_userpresetdir}
printf 'enable foxai-update-notify.path\nenable foxai-update-notify.service\n' > %{buildroot}%{_userpresetdir}/80-foxai-hello.preset
printf 'enable foxai-shell.service\n' > %{buildroot}%{_userpresetdir}/80-foxai-shell.preset
install -Dm0644 -t %{buildroot}%{_unitdir} systemd/*.timer systemd/*.target
install -Dm0644 -t %{buildroot}%{_datadir}/dbus-1/system-services dbus/*.service
install -Dm0644 -t %{buildroot}%{_datadir}/dbus-1/system.d dbus/*.conf
install -Dm0644 -t %{buildroot}%{_datadir}/polkit-1/actions dbus/*.policy
install -Dm0644 -t %{buildroot}%{_unitdir} systemd/*.service
install -Dm0644 repos/foxai-kernel.repo %{buildroot}%{_sysconfdir}/yum.repos.d/foxai-kernel.repo
install -Dm0644 repos/foxai-dnf.conf %{buildroot}%{_datadir}/dnf5/libdnf.conf.d/40-foxai.conf
install -d %{buildroot}%{_sysconfdir}/foxai-update/checks.d
# Removing a set of programs may never take the desktop along.
install -d %{buildroot}%{_sysconfdir}/dnf/protected.d
printf '%%s\n' foxai-update foxai-release plasma-desktop plasma-workspace kwin NetworkManager > %{buildroot}%{_sysconfdir}/dnf/protected.d/foxai.conf
install -d %{buildroot}%{_presetdir}
cat > %{buildroot}%{_presetdir}/80-foxai-update.preset <<PRESET
enable foxai-update-finalize.service
enable foxai-update-boot-check.service
enable foxai-update-emergency.service
enable foxai-update-auto.timer
PRESET
echo 'enable foxai-history.timer' > %{buildroot}%{_presetdir}/80-foxai-backup.preset

%post
%systemd_post foxai-update-finalize.service foxai-update-boot-check.service foxai-update-emergency.service foxai-update-auto.timer
# The finalize unit works when it is stopped, so it has to be running.
if [ -d /run/systemd/system ]; then
    systemctl start foxai-update-finalize.service foxai-update-auto.timer || :
fi

%preun
%systemd_preun foxai-update-finalize.service foxai-update-boot-check.service foxai-update-emergency.service foxai-update-auto.timer

%files
%{_bindir}/foxai-update
%{_bindir}/foxai-updated
%{_unitdir}/foxai-updated.service
%{_unitdir}/foxai-update-auto.timer
%{_unitdir}/foxai-recovery.service
%{_unitdir}/foxai-recovery.target
%{_datadir}/dbus-1/system-services/org.foxai.Update1.service
%{_datadir}/dbus-1/system.d/org.foxai.Update1.conf
%{_datadir}/polkit-1/actions/org.foxai.update.policy
%{_unitdir}/foxai-update-*.service
%{_presetdir}/80-foxai-update.preset
%config(noreplace) %{_sysconfdir}/yum.repos.d/foxai-kernel.repo
%config(noreplace) %{_sysconfdir}/dnf/protected.d/foxai.conf
%{_datadir}/dnf5/libdnf.conf.d/40-foxai.conf
%dir %{_sysconfdir}/foxai-update
%dir %{_sysconfdir}/foxai-update/checks.d

%post -n foxai-hello
%systemd_user_post foxai-update-notify.path foxai-update-notify.service

%preun -n foxai-hello
%systemd_user_preun foxai-update-notify.path foxai-update-notify.service

%files -n foxai-hello
%{_userunitdir}/foxai-update-notify.path
%{_userunitdir}/foxai-update-notify.service
%{_userpresetdir}/80-foxai-hello.preset
%{_bindir}/foxai-hello
%{_datadir}/applications/org.foxai.Hello.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.foxai.Hello.svg

%files -n foxai-driver
%{_bindir}/foxai-driver
%{_datadir}/applications/org.foxai.Driver.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.foxai.Driver.svg

%files -n foxai-security
%{_bindir}/foxai-security
%{_datadir}/applications/org.foxai.Security.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.foxai.Security.svg

%post -n foxai-backup
%systemd_post foxai-history.timer
if [ "$1" = 1 ] && [ -d /run/systemd/system ]; then
    systemctl start foxai-history.timer || :
fi

%preun -n foxai-backup
%systemd_preun foxai-history.timer

%files -n foxai-backup
%{_bindir}/foxai-backup
%{_datadir}/applications/org.foxai.Backup.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.foxai.Backup.svg
%{_datadir}/kio/servicemenus/foxai-versions.desktop
%{_unitdir}/foxai-history.service
%{_unitdir}/foxai-history.timer
%{_presetdir}/80-foxai-backup.preset

%files -n foxai-storage
%{_bindir}/foxai-storage
%{_datadir}/applications/org.foxai.Storage.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.foxai.Storage.svg
%{_datadir}/kio/servicemenus/foxai-size.desktop

%files -n foxai-style
%{_bindir}/foxai-style
%{_datadir}/applications/org.foxai.Style.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.foxai.Style.svg

%files -n foxai-privacy
%{_bindir}/foxai-privacy
%{_datadir}/applications/org.foxai.Privacy.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.foxai.Privacy.svg
%{_datadir}/kio/servicemenus/foxai-photo.desktop

%files -n foxai-time
%{_bindir}/foxai-time
%{_datadir}/applications/org.foxai.Time.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.foxai.Time.svg

%files -n foxai-welcome
%{_bindir}/foxai-welcome
%{_datadir}/applications/org.foxai.Welcome.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.foxai.Welcome.svg
%config(noreplace) %{_sysconfdir}/xdg/autostart/org.foxai.Welcome.desktop

%post -n foxai-shell
%systemd_user_post foxai-shell.service

%preun -n foxai-shell
%systemd_user_preun foxai-shell.service

%files -n foxai-shell
%{_bindir}/foxai-shell
%{_userunitdir}/foxai-shell.service
%{_userpresetdir}/80-foxai-shell.preset
%{_datadir}/applications/org.foxai.Shell.desktop
%{_datadir}/kglobalaccel/foxai-launcher.desktop
%{_datadir}/plasma/shells/org.kde.plasma.desktop/contents/updates/foxai-shell-layout.js

%changelog
* Sat Jan 02 2027 FoxAI OS Team <team@foxai.os> - 0.6.0-1
- Start board on the desktop with our programs, a search and the tour
- Dock, island and board begin as it was answered in the installer
- FoxAI Style: switches for the island, the start board and the dock
* Sat Jan 02 2027 FoxAI OS Team <team@foxai.os> - 0.5.1-1
- Packages come from the mirror that answers first, ten at a time
- FoxAI Hello: how long the last start took and what it waited for
- Launcher: a countdown, also shown in the island
- The clock of the panel keeps its date beside the time
* Fri Jan 01 2027 FoxAI OS Team <team@foxai.os> - 0.5.0-1
- FoxAI Hello: which packages an update changes; a report about problems
- Modes for games, programming and laptops; an island with time, music and battery
- FoxAI Welcome: dock, island, panel and sets of programs are chosen after installing
- Launcher: lock, sleep, restart and switch off; signs such as the degree sign
* Fri Jan 01 2027 FoxAI OS Team <team@foxai.os> - 0.4.0-1
- New: FoxAI Style, FoxAI Privacy, FoxAI Time, FoxAI Welcome
- Dock: counts and progress of programs, their own menu entries, other sizes, hides itself
- All windows take the accent colour and the text size of Plasma
- Dolphin: earlier versions, size of folders, photos without their place
* Fri Jan 01 2027 FoxAI OS Team <team@foxai.os> - 0.3.0-1
- New: FoxAI Backup, hourly history of the home folders and encrypted backups
- New: FoxAI Storage
- Launcher: sums, units, files and pages of the system settings
- Dock on every screen
* Thu Dec 31 2026 FoxAI OS Team <team@foxai.os> - 0.2.0-1
- Device check before kernel updates, tested and held kernels
- NVIDIA driver as an update that can be undone, signing key for Secure Boot
- New: FoxAI Driver, FoxAI Security, FoxAI Shell
* Wed Dec 30 2026 FoxAI OS Team <team@foxai.os> - 0.1.0-1
- First version
