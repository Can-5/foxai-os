#!/usr/bin/env bash
# Can the installer's package list be installed from today's repositories?
# The installer itself only waits when it cannot. Installs nothing, needs no
# rights. FOXAI_TEST_MIRROR: one mirror instead of Fedora's choice.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
KS="$HERE/../../iso/foxai-os.ks"
CACHE="$HOME/.cache/foxai-os-iso/resolve"; mkdir -p "$CACHE"
if [ -n "${FOXAI_TEST_MIRROR:-}" ]; then
    REPOS=("--repofrompath=f,$FOXAI_TEST_MIRROR/releases/45/Everything/x86_64/os"
           "--repofrompath=u,$FOXAI_TEST_MIRROR/updates/45/Everything/x86_64")
else
    L="https://mirrors.fedoraproject.org/metalink?arch=x86_64&repo="
    printf '[f]\nname=f\nmetalink=%sfedora-45\n[u]\nname=u\nmetalink=%supdates-released-f45\n' "$L" "$L" > "$CACHE/t.repo"
    REPOS=()
fi
LIST="$(sed -n '/^%packages/,/^%end/p' "$KS" | grep -vE '^(%|#|$)')"
# Our own packages are not in Fedora's repositories, but what they need is.
RPMS="${FOXAI_RPMS:-$HERE/../../rust/target/rpm}"
mapfile -t WANT < <(grep -v '^-' <<< "$LIST" | grep -v '^foxai-'
    rpm -qp --requires "$RPMS"/foxai-*.rpm 2> /dev/null | grep -vE '^(rpmlib|foxai-|config\(|/bin/sh|rtld)' | sort -u)
EXCLUDE="$(sed -n 's/^-//p' <<< "$LIST" | paste -sd,)"
[ ${#REPOS[@]} = 0 ] && DIR="$CACHE" || DIR=/nonexistent
unshare -r dnf5 --installroot="$CACHE/root" --setopt=reposdir="$DIR" --setopt=cachedir="$CACHE/cache" \
    --setopt=logdir="$CACHE" --disable-plugin='*' "${REPOS[@]}" --no-gpgchecks --releasever=45 --assumeno \
    --exclude="$EXCLUDE" install "${WANT[@]}" > "$CACHE/out.txt" 2>&1 || true
if grep -qE 'Problem|çözümlenemedi|Failed to resolve' "$CACHE/out.txt"; then
    grep -v 'matches only excluded' "$CACHE/out.txt" | tail -15; echo "FAIL: paket listesi kurulamıyor"; exit 1
fi
grep -qE 'Gelen paket|Total size' "$CACHE/out.txt" || { tail -5 "$CACHE/out.txt"; echo "FAIL: depolar okunamadı"; exit 1; }
echo "PASS: paket listesi kurulabiliyor ($(grep -E 'Kuruluyor: +[0-9]|Installing: +[0-9]' "$CACHE/out.txt" | grep -oE '[0-9]+') paket)"
