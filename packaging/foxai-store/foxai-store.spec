%global debug_package %{nil}
%global id io.github.can5.foxcenter

Name:           foxai-store
Version:        0.3.0
Release:        1%{?dist}
Summary:        Application store of FoxAI OS
License:        GPL-3.0-or-later
URL:            https://github.com/Can-5/foxcenter
ExclusiveArch:  x86_64
Requires:       gtk4 >= 4.14 libadwaita >= 1.5 adwaita-icon-theme polkit
Recommends:     git-core curl
# The same program under its own name.
Conflicts:      foxcenter-gui

%description
The window of FoxCenter with the name FoxAI Store. It shows every command
before it runs, and can undo what it did.

%install
install -Dm0755 "%{foxcenter}/target/gui-foxai/release/foxcenter-gui" %{buildroot}%{_bindir}/foxai-store
install -Dm0644 "%{foxcenter}/assets/%{id}.svg" -t %{buildroot}%{_datadir}/icons/hicolor/scalable/apps
install -Dm0644 "%{foxcenter}/LICENSE" %{buildroot}%{_datadir}/licenses/%{name}/LICENSE
# The file keeps its name: windows are matched to it.
install -d %{buildroot}%{_datadir}/applications
sed 's/^Name=.*/Name=FoxAI Store/; s/^Exec=.*/Exec=foxai-store/' "%{foxcenter}/assets/%{id}.desktop" > %{buildroot}%{_datadir}/applications/%{id}.desktop

%files
%license %{_datadir}/licenses/%{name}
%{_bindir}/foxai-store
%{_datadir}/applications/%{id}.desktop
%{_datadir}/icons/hicolor/scalable/apps/%{id}.svg

%changelog
* Thu Dec 31 2026 FoxAI OS Team <team@foxai.os> - 0.3.0-1
- FoxCenter 0.3.0 as FoxAI Store
