#!/usr/bin/env bash
# AppImage includes SrcStart; GTK and WebKitGTK come from the host distribution.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -sm)" == "Linux x86_64" ]]
mkdir -p .srcstart-test-home dist
stage="$(mktemp -d "$PWD/.srcstart-test-home/linux-package.XXXXXXXX")"
export SRCSTART_HOME="$stage/home" SRCSTART_APPS_DIR="$stage/applications"
appdir="$stage/SrcStart.AppDir"
mkdir -p "$appdir/usr/bin" "$stage/check"
base=srcstart-linux-x86_64
[[ ! -e "dist/$base.tar.gz" && ! -e "dist/$base.AppImage" ]]
install -m755 target/release/{srcstart,srcstart-runner} "$appdir/usr/bin/"
tar -czf "$stage/$base.tar.gz" -C "$appdir/usr/bin" srcstart srcstart-runner
tar -xzf "$stage/$base.tar.gz" -C "$stage/check"
for exe in srcstart srcstart-runner; do
  cmp "target/release/$exe" "$stage/check/$exe"
done
version="$("$stage/check/srcstart" --version)"
cat > "$appdir/AppRun" <<'SH'
#!/bin/sh
exec "$(dirname "$0")/usr/bin/srcstart" "$@"
SH
chmod +x "$appdir/AppRun"
cat > "$appdir/srcstart.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=SrcStart
Exec=srcstart
Icon=srcstart
Terminal=false
Categories=Development;
DESKTOP
cp packaging/srcstart.svg "$appdir/"
desktop-file-validate "$appdir/srcstart.desktop"
download() {
  curl -fsSL --retry 3 --proto '=https' "$1" -o "$stage/$2"
  echo "$3  $stage/$2" | sha256sum -c -
}
download https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage tool \
  ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
download https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 runtime \
  2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x "$stage/tool"
ARCH=x86_64 "$stage/tool" --appimage-extract-and-run --runtime-file "$stage/runtime" \
  "$appdir" "$stage/$base.AppImage"
[[ "$("$stage/$base.AppImage" --appimage-extract-and-run --version)" == "$version" ]]
"$stage/$base.AppImage" --appimage-extract-and-run install fixtures/static-hello
desktop-file-validate "$SRCSTART_APPS_DIR/srcstart-static-hello.desktop"
cmp "$SRCSTART_HOME/bundles/static-hello/srcstart-runner" target/release/srcstart-runner
"$stage/check/srcstart" uninstall static-hello --purge-data
mv "$stage/$base.tar.gz" "$stage/$base.AppImage" dist/
wc -c dist/"$base".*
