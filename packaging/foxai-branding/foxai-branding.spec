Name:           foxai-branding
Version:        45
Release:        4%{?dist}
Summary:        The look of FoxAI OS
# The signs of the keyboard on the start screen come from Plymouth's Spinner.
License:        MIT AND GPL-2.0-or-later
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
Source10:       plymouth
Source11:       splash
Source12:       layout.js
Source13:       theme.sh
Source14:       kdeglobals
Source15:       ksplashrc
Source16:       FoxAILight.colors
Source17:       FoxAIDark.colors
Source18:       previews
Source19:       kscreenlockerrc
Source20:       knighttimerc
Source21:       tan-light.svg
Source22:       tan-dark.svg
BuildArch:      noarch
BuildRequires:  systemd-rpm-macros
BuildRequires:  plymouth-theme-spinner
Requires:       plymouth-plugin-two-step
Requires:       plymouth-plugin-label
Requires(posttrans): plymouth-scripts

%description
Start screen, login, splash screen, global themes, colours and wallpaper of
FoxAI OS, light and dark. They are defaults: what a user has chosen stays.

%install
W=%{buildroot}%{_datadir}/wallpapers/FoxAI
install -Dm0644 "%{SOURCE2}" $W/metadata.json
install -Dm0644 "%{SOURCE0}" $W/contents/images/3840x2160.svg
install -Dm0644 "%{SOURCE1}" $W/contents/images_dark/3840x2160.svg
N=%{buildroot}%{_datadir}/wallpapers/FoxAI-Tan
install -Dm0644 "%{SOURCE21}" $N/contents/images/3840x2160.svg
install -Dm0644 "%{SOURCE22}" $N/contents/images_dark/3840x2160.svg
echo '{ "KPlugin": { "Id": "FoxAI-Tan", "Name": "FoxAI OS, tan", "License": "MIT" } }' > $N/metadata.json
install -Dm0644 "%{SOURCE3}" %{buildroot}%{_datadir}/plasma/shells/org.kde.plasma.desktop/contents/updates/foxai-desktop.js
install -Dm0644 "%{SOURCE4}" %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/foxai-logo.svg
install -Dm0644 "%{SOURCE5}" %{buildroot}%{_sysconfdir}/xdg/plasma-workspace/env/zz-foxai.sh
install -Dm0644 "%{SOURCE6}" %{buildroot}%{_datadir}/foxai/no-touch-xdg/kwinrc
install -Dm0644 "%{SOURCE7}" %{buildroot}%{_prefix}/lib/plasmalogin/plasmalogin.conf.d/90-foxai.conf
install -Dm0755 "%{SOURCE8}" %{buildroot}%{_libexecdir}/foxai/login/plasma-keyboard
install -Dm0644 "%{SOURCE9}" %{buildroot}%{_userunitdir}/plasma-login-kwin_wayland.service.d/10-foxai-login.conf

# Start screen
T=%{buildroot}%{_datadir}/plymouth/themes/foxai
install -d $T
install -m0644 "%{SOURCE10}"/* $T/
for sign in capslock keyboard keymap-render; do
    install -m0644 %{_datadir}/plymouth/themes/spinner/$sign.png $T/
done

# Global themes
for kind in light dark; do
    L=%{buildroot}%{_datadir}/plasma/look-and-feel/org.foxai.$kind.desktop
    bash "%{SOURCE13}" $L $kind
    install -Dm0644 "%{SOURCE12}" $L/contents/layouts/org.kde.plasma.desktop-layout.js
    install -Dm0644 "%{SOURCE11}/Splash.qml" $L/contents/splash/Splash.qml
    install -Dm0644 "%{SOURCE4}" $L/contents/splash/images/foxai-logo.svg
    install -d $L/contents/previews
    install -m0644 "%{SOURCE18}"/$kind/* $L/contents/previews/
done
install -Dm0644 "%{SOURCE16}" %{buildroot}%{_datadir}/color-schemes/FoxAILight.colors
install -Dm0644 "%{SOURCE17}" %{buildroot}%{_datadir}/color-schemes/FoxAIDark.colors
install -Dm0644 "%{SOURCE14}" %{buildroot}%{_datadir}/foxai/xdg/kdeglobals
install -Dm0644 "%{SOURCE15}" %{buildroot}%{_datadir}/foxai/xdg/ksplashrc
install -Dm0644 "%{SOURCE19}" %{buildroot}%{_datadir}/foxai/xdg/kscreenlockerrc
install -Dm0644 "%{SOURCE20}" %{buildroot}%{_datadir}/foxai/xdg/knighttimerc

%posttrans
# Only in place of Fedora's own choice. It is seen from the next boot image on.
if [ "$(plymouth-set-default-theme 2>/dev/null)" = bgrt ]; then
    plymouth-set-default-theme foxai || :
fi

%postun
if [ $1 -eq 0 ] && [ "$(plymouth-set-default-theme 2>/dev/null)" = foxai ]; then
    plymouth-set-default-theme --reset || :
fi

%files
%{_datadir}/plymouth/themes/foxai
%{_datadir}/plasma/look-and-feel/org.foxai.light.desktop
%{_datadir}/plasma/look-and-feel/org.foxai.dark.desktop
%{_datadir}/color-schemes/FoxAILight.colors
%{_datadir}/color-schemes/FoxAIDark.colors
%{_libexecdir}/foxai
%{_userunitdir}/plasma-login-kwin_wayland.service.d
%{_prefix}/lib/plasmalogin/plasmalogin.conf.d/90-foxai.conf
%{_datadir}/wallpapers/FoxAI
%{_datadir}/wallpapers/FoxAI-Tan
%{_sysconfdir}/xdg/plasma-workspace/env/zz-foxai.sh
%{_datadir}/foxai
%{_datadir}/icons/hicolor/scalable/apps/foxai-logo.svg
%{_datadir}/plasma/shells/org.kde.plasma.desktop/contents/updates/foxai-desktop.js

%changelog
* Sat Jan 02 2027 FoxAI OS Team <team@foxai.os> - 45-4
- New wallpaper for new users, with a light and a dark picture

* Fri Jan 01 2027 FoxAI OS Team <team@foxai.os> - 45-3
- Start screen, splash screen and global themes of our own, light and dark

* Fri Jan 01 2027 FoxAI OS Team <team@foxai.os> - 45-2
- Start the on-screen keyboard of the login screen only where it is needed

* Wed Dec 30 2026 FoxAI OS Team <team@foxai.os> - 45-1
- First package
