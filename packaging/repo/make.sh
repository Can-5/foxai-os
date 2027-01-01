#!/usr/bin/env bash
# Makes the signed FoxAI OS package source from the RPMs in rust/target/rpm.
#   make.sh OUTPUT_FOLDER   packages that already lie there stay: a computer can
#                           go back to them
# The secret key is in ~/.config/foxai-os-imza. It never leaves that folder.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT="${1:?Hedef klasör gerekli}"; HERE="$ROOT/packaging/repo"
KEY=A18DEFF338CDAE48406D11ABD7219AAB9DC90FCD
KEYRING="$ROOT/packaging/foxai-release/SOURCES/foxai-os.gpg"
export GNUPGHOME="$HOME/.config/foxai-os-imza"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}"
# rpmsign and createrepo_c are used from the cache when they are not installed.
tool() { command -v "$1" || { [ -x "$2/usr/bin/$1" ] && echo "$2/usr/bin/$1"; } || { echo "$1 bulunamadı" >&2; exit 1; }; }
RPMSIGN="$(tool rpmsign "$CACHE/foxai-os-sign/tools")"
CREATEREPO="$(tool createrepo_c "$CACHE/foxai-os-iso/tools")"

DIR="$OUT/repo/45/x86_64"; mkdir -p "$DIR"
for name in foxai-release foxai-branding foxai-update foxai-hello foxai-driver foxai-security foxai-backup foxai-storage foxai-style foxai-privacy foxai-time foxai-welcome foxai-shell foxai-store foxai-apps $(sed -n 's/^\([^#|]*\)|.*/foxai-\1/p' "$ROOT/packaging/foxai-apps/apps.txt"); do
    new="$(ls -t "${FOXAI_RPMS:-$ROOT/rust/target/rpm}/$name"-[0-9]*.rpm | head -1)"
    # The same version with other contents would confuse every computer.
    [ ! -e "$DIR/$(basename "$new")" ] || { echo "zaten yayında: $(basename "$new")"; continue; }
    # -c reads to the end: a pipe that closes early would look like "not found".
    if rpm2cpio "$new" | LC_ALL=C grep -acF "$HOME" > /dev/null; then echo "$(basename "$new"): ev klasörünün adı içinde" >&2; exit 1; fi
    [ "$(rpm -qp --qf '%{BUILDHOST}' "$new" 2>/dev/null)" = localhost ] || { echo "$(basename "$new"): bilgisayarın adı içinde" >&2; exit 1; }
    cp "$new" "$DIR/"
    "$RPMSIGN" --define "_openpgp_sign gpg" --define "_openpgp_sign_id $KEY" --define "_gpg_name $KEY" --addsign "$DIR/$(basename "$new")" > /dev/null
done
# Each signature is checked with the public key only.
DB="$(mktemp -d)"; trap 'rm -rf "$DB"' EXIT
rpmkeys --dbpath "$DB" --import "$ROOT/packaging/foxai-release/SOURCES/RPM-GPG-KEY-foxai-os-45"
for p in "$DIR"/*.rpm; do rpmkeys --dbpath "$DB" --define '_pkgverify_level signature' -K "$p" > /dev/null || { echo "imza geçersiz: $p" >&2; exit 1; }; done
LD_LIBRARY_PATH="$CACHE/foxai-os-iso/tools/usr/lib64" "$CREATEREPO" --quiet --update "$DIR"
sign() { rm -f "$2"; gpg --batch --quiet --local-user "$KEY" "${@:3}" --detach-sign --output "$2" "$1"; gpgv --quiet --keyring "$KEYRING" "$2" "$1"; }
sign "$DIR/repodata/repomd.xml" "$DIR/repodata/repomd.xml.asc" --armor
cp "$HERE/kernels.json" "$OUT/kernels.json"; sign "$OUT/kernels.json" "$OUT/kernels.json.sig"
# GitHub would otherwise leave out names with an underscore.
touch "$OUT/.nojekyll"
ls "$DIR"; du -sh "$OUT" | cut -f1
