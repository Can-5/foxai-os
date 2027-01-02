# One of our own programs, taken unchanged from its released package.
# build.sh gives: app, appversion, apprelease, about, old, root, filelist, needs
%global debug_package %{nil}
# The files stay byte for byte as released, except the menu entry: a Turkish
# line, and the name that lets its windows find their icon.
%global __os_install_post %{nil}
%global source_date_epoch_from_changelog 0
%global _build_id_links none

Name:           foxai-%{app}
Version:        %{appversion}
Release:        %{apprelease}%{?dist}
Summary:        %{about}
License:        %{applicense}
URL:            https://github.com/Can-5/%{project}
ExclusiveArch:  x86_64
AutoReqProv:    no
Requires:       %{needs}
# The same files under the program's own name.
Conflicts:      %{old}

%description
%{about}. The released program of %{url}, signed for FoxAI OS. It does not
start by itself.

%install
cp -a "%{root}/." %{buildroot}/

%files -f %{filelist}
