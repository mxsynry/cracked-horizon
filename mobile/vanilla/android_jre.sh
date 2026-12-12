#!/usr/bin/env bash
# Build the Amethyst runtime layout from durable OpenJDK releases.
set -euo pipefail
destination="$PWD/app_pojavlauncher/src/main/assets/components/jre"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
mkdir inputs
command -v pack200 >/dev/null
base=https://github.com/AngelAuraMC/angelauramc-openjdk-build/releases/download/download_jre8
for arch in arm arm64 x86 x86_64; do
  curl -fLsS --retry 3 "$base/jre8-android-$arch.tar.xz" -o "inputs/jre8-android-$arch-release.tar.xz"
done
revision=f03a5a05d76394bc3e91317e9ff4b8c21e5cb802
curl -fLsS --retry 3 "https://raw.githubusercontent.com/AngelAuraMC/angelauramc-openjdk-build/$revision/repackjre.sh" -o repackjre.sh
sha256sum -c <<'SHA256'
9dbee3b09af5f170e2ed9dd596bc81d0e573c88f8bf760c59c8fadbb9073d1e7  inputs/jre8-android-arm-release.tar.xz
9a59124d9791957d55c68be664ab76831f336cf2e1e1cd4414220c6fdbf0e06d  inputs/jre8-android-arm64-release.tar.xz
b96ce49fab52b28688dccc1a7d85dfc6d0f4048636aac826e1967524b28f75af  inputs/jre8-android-x86-release.tar.xz
b1fbcef4965c17925894febe8216d089c6dd47b37950b5f945a89616443c1d0e  inputs/jre8-android-x86_64-release.tar.xz
b86a52fc77c4129a72be77b2ad2ad3b48f65a5cb6760a51a67090f55b97a2200  repackjre.sh
SHA256
GITHUB_SHA="$revision" bash repackjre.sh "$PWD/inputs" "$destination"
for arch in arm arm64 x86 x86_64; do
  xz -t "$destination/bin-$arch.tar.xz"
done
tar tf "$destination/universal.tar.xz" | grep -x 'lib/rt.jar.pack'
