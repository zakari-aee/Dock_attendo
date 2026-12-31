#!/bin/bash
# Build on the oldest desktop ABI you plan to support. Set RUNTIME to a Type 2 x86_64 AppImage runtime.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "$#" = 0 ]; then
    cargo build --release --locked
    binary=target/release/tempo-dock
else
    binary=$1
fi
mkdir -p dist
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
if [ -z "${RUNTIME:-}" ]; then
    RUNTIME="$temp/runtime"
    curl -fsSL --retry 2 https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64 -o "$RUNTIME"
    echo "617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46  $RUNTIME" | sha256sum -c - || {
        echo "Runtime changed. Set RUNTIME to a verified local Type 2 runtime." >&2
        exit 1
    }
fi
dir="$temp/Tempo.AppDir"
mkdir -p "$dir/usr/bin" "$dir/usr/share/doc/tempo"
install -m755 "$binary" "$dir/usr/bin/tempo-dock"
install -m755 packaging/AppRun "$dir/AppRun"
cp packaging/tempo.desktop packaging/tempo.svg "$dir/"
cp assets/Inter-LICENSE.txt packaging/NOTICES.txt "$dir/usr/share/doc/tempo/"
ln -s tempo.svg "$dir/.DirIcon"
mksquashfs "$dir" "$temp/content.sqfs" -noappend -all-root -comp gzip -processors 2 -no-xattrs -quiet -no-progress
output=dist/Tempo-x86_64.AppImage
cat "$RUNTIME" "$temp/content.sqfs" > "$output"
chmod 755 "$output"
"$output" --appimage-extract-and-run --version
