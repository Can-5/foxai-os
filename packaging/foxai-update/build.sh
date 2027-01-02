#!/usr/bin/env bash
# Builds the foxai-update RPM. Output: rust/target/rpm/ (or $FOXAI_RPMS)
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SPEC="$ROOT/packaging/foxai-update/foxai-update.spec"
NAME="foxai-update-$(sed -n 's/^Version: *//p' "$SPEC")"
TOP="${XDG_CACHE_HOME:-$HOME/.cache}/foxai-os-rpm"
rm -rf "$TOP"; mkdir -p "$TOP/SOURCES" "$TOP/src/$NAME/.cargo"
cd "$ROOT/rust"
cp -r Cargo.toml Cargo.lock crates systemd repos dbus desktop autostart servicemenus plasma "$TOP/src/$NAME/"
cargo vendor --quiet --locked "$TOP/src/$NAME/vendor" > "$TOP/vendor.toml"
sed 's|^directory = .*|directory = "vendor"|' "$TOP/vendor.toml" > "$TOP/src/$NAME/.cargo/config.toml"
tar -C "$TOP/src" --owner=0 --group=0 --numeric-owner -czf "$TOP/SOURCES/$NAME.tar.gz" "$NAME"
# Keeps this user's folder names out of the program.
# Compiled crates are kept between builds.
export CARGO_TARGET_DIR="$TOP-target"
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$TOP=/build"$'\x1f'"--remap-path-prefix=$HOME=/home"
# Each program is linked as a whole, which takes up to 2 GB. One for each
# processor at once has brought a computer with 16 GB to its end.
FREE="$(awk '/^MemAvailable/ {print int($2 / 1048576)}' /proc/meminfo)"
JOBS=$((FREE / 2)); [ "$JOBS" -ge 1 ] || JOBS=1; [ "$JOBS" -le "$(nproc)" ] || JOBS="$(nproc)"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$JOBS}"
rpmbuild --quiet --define "_buildhost localhost" --nodeps --define "_topdir $TOP" -bb "$SPEC"
mkdir -p "${FOXAI_RPMS:-$ROOT/rust/target/rpm}"
cp "$TOP"/RPMS/x86_64/*.rpm "${FOXAI_RPMS:-$ROOT/rust/target/rpm}/"
ls "${FOXAI_RPMS:-$ROOT/rust/target/rpm}/"
