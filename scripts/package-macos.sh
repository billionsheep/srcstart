#!/usr/bin/env bash
# Build from a pair of existing binaries. Leave the input executables untouched.
set -euo pipefail
cd "$(dirname "$0")/.."
bin="$(cd "${1:-target/release}" && pwd)"
out="${2:-dist}"
mkdir -p "$out" .srcstart-test-home
out="$(cd "$out" && pwd)"
stage="$(mktemp -d "$PWD/.srcstart-test-home/macos-package.XXXXXXXX")"
export SRCSTART_HOME="$stage/home" SRCSTART_APPS_DIR="$stage/Applications"
export CFFIXED_USER_HOME="$stage/profile" COPYFILE_DISABLE=1
mkdir -p "$SRCSTART_HOME" "$SRCSTART_APPS_DIR" "$stage/profile" "$stage/image" "$stage/cli" "$stage/mount"
arch="$(lipo -archs "$bin/srcstart")"
[[ "$arch" == arm64 || "$arch" == x86_64 ]]
[[ "$(lipo -archs "$bin/srcstart-runner")" == "$arch" ]]
base="srcstart-macos-$arch"
[[ ! -e "$out/$base.dmg" && ! -e "$out/$base.tar.gz" ]]
version="$("$bin/srcstart" --version)"
tar -czf "$stage/$base.tar.gz" -C "$bin" srcstart srcstart-runner
tar -xzf "$stage/$base.tar.gz" -C "$stage/cli"
for exe in srcstart srcstart-runner; do
  cmp "$bin/$exe" "$stage/cli/$exe"
  test -x "$stage/cli/$exe"
done
app="$stage/image/SrcStart.app"
"$stage/cli/srcstart" studio --bundle "$app"
codesign --verify --strict --deep "$app"
hdiutil create -quiet -fs HFS+ -volname SrcStart -format UDZO -srcfolder "$stage/image" "$stage/$base.dmg"
hdiutil verify -quiet "$stage/$base.dmg"
hdiutil attach -readonly -quiet -nobrowse -noautoopen -mountpoint "$stage/mount" "$stage/$base.dmg"
trap 'hdiutil detach -quiet "$stage/mount"' EXIT
mounted="$stage/mount/SrcStart.app"
codesign --verify --strict --deep "$mounted"
for exe in srcstart srcstart-runner; do
  [[ "$(lipo -archs "$mounted/Contents/MacOS/$exe")" == "$arch" ]]
done
[[ "$("$mounted/Contents/MacOS/srcstart" --version)" == "$version" ]]
hdiutil detach -quiet "$stage/mount"
trap - EXIT
mv "$stage/$base.dmg" "$stage/$base.tar.gz" "$out/"
echo "$version $arch: mounted DMG, strict signature and CLI round trip passed"
wc -c "$out/$base.dmg" "$out/$base.tar.gz"
