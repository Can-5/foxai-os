#!/usr/bin/env bash
# Builds the packages without compiled code. Output: rust/target/rpm/ (or $FOXAI_RPMS)
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOP="${XDG_CACHE_HOME:-$HOME/.cache}/foxai-os-rpm-noarch"
# Only what this run builds is copied.
rm -rf "${TOP:?}/RPMS"
mkdir -p "${FOXAI_RPMS:-$ROOT/rust/target/rpm}"
for name in foxai-release foxai-branding; do
    rpmbuild --quiet --define "_buildhost localhost" --define "_topdir $TOP" --define "_sourcedir $ROOT/packaging/$name/SOURCES" -bb "$ROOT/packaging/$name/$name.spec"
done
cp "$TOP"/RPMS/noarch/*.rpm "${FOXAI_RPMS:-$ROOT/rust/target/rpm}/"
