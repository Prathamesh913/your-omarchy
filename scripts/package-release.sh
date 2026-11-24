#!/usr/bin/env bash
# Builds the tarball attached to a GitHub release.
set -euo pipefail

cd "$(dirname "$0")/.."

version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}"
name="your-omarchy-$version"
stage="dist/$name"

cargo build --release --locked -p your-omarchy -p your-omarchy-track

rm -rf "$stage"
mkdir -p "$stage"
cp target/release/your-omarchy target/release/your-omarchy-track "$stage/"
cp packaging/your-omarchy-track.service \
   packaging/your-omarchy-weekly.service \
   packaging/your-omarchy-weekly.timer \
   packaging/your-omarchy.desktop \
   "$stage/"
cp assets/icon.svg "$stage/icon.svg"
cp scripts/update-theme-icon.py "$stage/update-theme-icon.py"
cp packaging/release-install.sh "$stage/install.sh"
cp README.md LICENSE "$stage/"

tar -C dist -czf "dist/$name-x86_64-linux.tar.gz" "$name"
( cd dist && sha256sum "$name-x86_64-linux.tar.gz" > "$name-x86_64-linux.tar.gz.sha256" )

echo "dist/$name-x86_64-linux.tar.gz"
