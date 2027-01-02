#!/usr/bin/env bash
# Packs the released programs of apps.txt as foxai-* packages: the package
# source of FoxAI OS delivers no other names. Output: rust/target/rpm/ (or
# $FOXAI_RPMS). A download counts only with the checksum in apps.txt.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; ROOT="$(cd "$HERE/../.." && pwd)"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}"; GOT="$CACHE/foxai-os-apps"; TOP="$CACHE/foxai-os-rpm-apps"
OUT="${FOXAI_RPMS:-$ROOT/rust/target/rpm}"; mkdir -p "$OUT" "$GOT" "$TOP"
RPM=(rpmbuild --quiet --nodeps -bb --define "_buildhost localhost" --define "_topdir $TOP")
members=()
while IFS='|' read -r app project version release file sum about; do
    case "$app" in ''|'#'*) continue ;; esac
    members+=("foxai-$app")
    from="$GOT/$project/$file"; mkdir -p "$GOT/$project"
    [ -f "$from" ] || curl -fsSL --retry 3 -o "$from" "https://github.com/Can-5/$project/releases/download/v$version/$file"
    echo "$sum  $from" | sha256sum -c --quiet
    root="$TOP/root-$app"; list="$TOP/$app.files"
    rm -rf "$root"; mkdir -p "$root"
    # cpio may stop reading before rpm2cpio has written its last zeros. So the
    # files themselves are checked, not how the two ended.
    { rpm2cpio "$from" || :; } | cpio -idm --quiet --no-absolute-filenames -D "$root"
    (cd "$root" && rpm -qp --qf '[%{FILEDIGESTS}  .%{FILENAMES}\n]' "$from" 2> /dev/null | grep -E '^[0-9a-f]{64}  ' | sha256sum -c --quiet --strict)
    # Nothing but the program: no service, autostart, rule for devices or setuid.
    odd="$(cd "$root" && find . -type f \( -path './etc/*' -o -path '*/systemd/*' -o -path '*/udev/*' -o -path '*/autostart/*' -o -perm /6000 \))"
    [ -z "$odd" ] || { echo "$app: beklenmeyen dosya: $odd" >&2; exit 1; }
    [ -z "$(rpm -qp --scripts "$from" 2> /dev/null)" ] || { echo "$app: paketinde betik var" >&2; exit 1; }
    for d in "$root"/usr/share/applications/*.desktop; do
        grep -q '^Comment\[tr\]=' "$d" || sed -i "/^Comment=/a Comment[tr]=$about" "$d"
        # KWin finds the icon of a window only when the entry is named like it. In
        # Turkish "i" does not lie between a and z.
        class="$(LC_ALL=C sed -n 's/^StartupWMClass=\([a-z0-9.-]*\)$/\1/p' "$d" | head -1)"
        [ -z "$class" ] || [ -e "$(dirname "$d")/$class.desktop" ] || mv "$d" "$(dirname "$d")/$class.desktop"
    done
    # Shared folders belong to other packages.
    (cd "$root" && find . \( -type f -o -type l \) -printf '"/%P"\n'
        find . -mindepth 3 -type d -path './usr/lib/*' -printf '%%dir "/%P"\n'
        find . -mindepth 5 -type d -path './usr/share/licenses/*' -printf '%%dir "/%P"\n') > "$list"
    needs="$(rpm -qp --requires "$from" 2> /dev/null | grep -v '^rpmlib(' | sort -u | paste -sd, | sed 's/,/, /g')"
    "${RPM[@]}" --define "app $app" --define "project $project" --define "appversion $version" --define "apprelease $release" \
        --define "about $about" --define "old $(rpm -qp --qf '%{NAME}' "$from" 2> /dev/null)" \
        --define "applicense $(rpm -qp --qf '%{LICENSE}' "$from" 2> /dev/null)" \
        --define "root $root" --define "filelist $list" --define "needs $needs" "$HERE/app.spec"
    # Everything the released package needs, ours needs too.
    made="$(ls "$TOP/RPMS/x86_64/foxai-$app-$version-$release".*.rpm)"
    diff <(rpm -qp --requires "$from" 2> /dev/null | grep -v '^rpmlib(' | sort -u) <(rpm -qp --requires "$made" | grep -v '^rpmlib(' | sort -u)
    cp "$TOP/RPMS/x86_64/foxai-$app-$version-$release".*.rpm "$OUT/"
done < "$HERE/apps.txt"
"${RPM[@]}" --define "members ${members[*]}" "$HERE/foxai-apps.spec"
cp "$TOP"/RPMS/noarch/foxai-apps-*.rpm "$OUT/"
