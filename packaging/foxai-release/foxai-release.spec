Name:           foxai-release
Version:        45
Release:        3%{?dist}
Summary:        FoxAI OS release identity
License:        MIT
URL:            https://github.com/Can-5/foxai-os
Source0:        os-release
Source1:        foxai.repo
Source2:        RPM-GPG-KEY-foxai-os-45
Source3:        foxai-os.gpg
BuildArch:      noarch
Requires:       fedora-release-common

%description
Makes /etc/os-release name FoxAI OS. Fedora's own file stays in /usr/lib, and
its release packages stay installed, so Fedora's updates keep working. Brings the
FoxAI OS package source and its key.

%install
install -Dm0644 "%{SOURCE0}" %{buildroot}%{_prefix}/lib/foxai-release/os-release
install -Dm0644 "%{SOURCE1}" %{buildroot}%{_sysconfdir}/yum.repos.d/foxai.repo
install -Dm0644 "%{SOURCE2}" %{buildroot}%{_sysconfdir}/pki/rpm-gpg/RPM-GPG-KEY-foxai-os-45
install -Dm0644 "%{SOURCE3}" %{buildroot}%{_prefix}/share/foxai-release/foxai-os.gpg

# /etc/os-release is a link that belongs to fedora-release-common. os-release(5)
# lets the administrator put a file there. Fedora's updates bring the link
# back, so this runs after each of them too.
%triggerin -- fedora-release-common
ln -sfn ../usr/lib/foxai-release/os-release /etc/os-release

%postun
if [ "$1" = 0 ]; then
    ln -sfn ../usr/lib/os-release /etc/os-release
fi

%files
%{_prefix}/lib/foxai-release
%{_prefix}/share/foxai-release
%{_sysconfdir}/pki/rpm-gpg/RPM-GPG-KEY-foxai-os-45
%config(noreplace) %{_sysconfdir}/yum.repos.d/foxai.repo

%changelog
* Thu Dec 31 2026 FoxAI OS Team <team@foxai.os> - 45-3
- FoxAI OS package source and its key
* Wed Dec 30 2026 FoxAI OS Team <team@foxai.os> - 45-2
- No longer conflicts with fedora-release-common
* Thu Dec 10 2026 FoxAI OS Team <team@foxai.os> - 45-1
- Initial FoxAI OS 45 release identity
