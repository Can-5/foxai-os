#!/usr/bin/env bash
# Builds foxai-store from the FoxCenter project beside this one (or in
# $FOXCENTER). Output: rust/target/rpm/ (or $FOXAI_RPMS)
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SOURCE="$(cd "${FOXCENTER:-$ROOT/../foxcenter}" && pwd)"
TOP="${XDG_CACHE_HOME:-$HOME/.cache}/foxai-os-rpm-store"
[ -z "$(git -C "$SOURCE" status --porcelain)" ] || { echo "FoxCenter'da kaydedilmemiş değişiklik var" >&2; exit 1; }
FOXCENTER_NAME="FoxAI Store" FOXCENTER_TARGET=target/gui-foxai "$SOURCE/tools/gui.sh" build
mkdir -p "${FOXAI_RPMS:-$ROOT/rust/target/rpm}"
rpmbuild --quiet --define "_buildhost localhost" --nodeps --define "_topdir $TOP" --define "foxcenter $SOURCE" -bb "$ROOT/packaging/foxai-store/foxai-store.spec"
cp "$TOP"/RPMS/x86_64/foxai-store-*.rpm "${FOXAI_RPMS:-$ROOT/rust/target/rpm}/"
