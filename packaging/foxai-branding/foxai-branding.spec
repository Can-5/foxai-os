Name:           foxai-branding
Version:        45
Release:        2%{?dist}
Summary:        FoxAI OS wallpaper, icon and desktop defaults
License:        MIT
URL:            https://github.com/Can-5/foxai-os
Source0:        foxai-light.svg
Source1:        foxai-dark.svg
Source2:        metadata.json
Source3:        foxai-desktop.js
Source4:        foxai-logo.svg
Source5:        zz-foxai.sh
Source6:        kwinrc
Source7:        90-foxai.conf
Source8:        plasma-keyboard
Source9:        10-foxai-login.conf
BuildArch:      noarch
BuildRequires:  systemd-rpm-macros

%description
The FoxAI OS wallpaper for light and dark themes. New users start with it.

%install
W=%{buildroot}%{_datadir}/wallpapers/FoxAI
install -Dm0644 "%{SOURCE2}" $W/metadata.json
install -Dm0644 "%{SOURCE0}" $W/contents/images/3840x2160.svg
install -Dm0644 "%{SOURCE1}" $W/contents/images_dark/3840x2160.svg
install -Dm0644 "%{SOURCE3}" %{buildroot}%{_datadir}/plasma/shells/org.kde.plasma.desktop/contents/updates/foxai-desktop.js
install -Dm0644 "%{SOURCE4}" %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/foxai-logo.svg
install -Dm0644 "%{SOURCE5}" %{buildroot}%{_sysconfdir}/xdg/plasma-workspace/env/zz-foxai.sh
install -Dm0644 "%{SOURCE6}" %{buildroot}%{_datadir}/foxai/no-touch-xdg/kwinrc
install -Dm0644 "%{SOURCE7}" %{buildroot}%{_prefix}/lib/plasmalogin/plasmalogin.conf.d/90-foxai.conf
install -Dm0755 "%{SOURCE8}" %{buildroot}%{_libexecdir}/foxai/login/plasma-keyboard
install -Dm0644 "%{SOURCE9}" %{buildroot}%{_userunitdir}/plasma-login-kwin_wayland.service.d/10-foxai-login.conf

%files
%{_libexecdir}/foxai
%{_userunitdir}/plasma-login-kwin_wayland.service.d
%{_prefix}/lib/plasmalogin/plasmalogin.conf.d/90-foxai.conf
%{_datadir}/wallpapers/FoxAI
%{_sysconfdir}/xdg/plasma-workspace/env/zz-foxai.sh
%{_datadir}/foxai
%{_datadir}/icons/hicolor/scalable/apps/foxai-logo.svg
%{_datadir}/plasma/shells/org.kde.plasma.desktop/contents/updates/foxai-desktop.js

%changelog
* Fri Jan 01 2027 FoxAI OS Team <team@foxai.os> - 45-2
- Start the on-screen keyboard of the login screen only where it is needed

* Wed Dec 30 2026 FoxAI OS Team <team@foxai.os> - 45-1
- First package
