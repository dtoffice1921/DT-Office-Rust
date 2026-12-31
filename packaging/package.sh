#!/usr/bin/env bash
# Run from the repository root after cargo build --release.
set -euo pipefail
release="${CARGO_TARGET_DIR:-rust/target}/release"
name=DT-Office
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir -p dist
python3 packaging/notices.py "$work/THIRD-PARTY.txt"
os=$(uname -s)
arch=$(uname -m)
case "$os" in
 Darwin)
   target="$work/$name.app/Contents"
   mkdir -p "$target/MacOS" "$target/Resources"
   cp "$release/dt-office" "$target/MacOS/dt-office"
   cp packaging/Info.plist "$target/"
   cp "$work/THIRD-PARTY.txt" LICENSE NOTICE LICENSE-UNICODE.txt "$target/Resources"
   cp rust/desktop/assets/NOTICE "$target/Resources/FONT-NOTICE"
   codesign --force --sign - "$work/$name.app"
   codesign --verify --deep --strict "$work/$name.app"
   ditto -c -k --keepParent "$work/$name.app" "dist/$name-macOS-$arch.zip"
   ;;
 Linux)
   mkdir -p "$work/$name"
   cp "$release/dt-office" "$work/THIRD-PARTY.txt" LICENSE NOTICE LICENSE-UNICODE.txt "$work/$name/"
   cp rust/desktop/assets/NOTICE "$work/$name/FONT-NOTICE"
   tar -czf "dist/$name-Linux-$arch.tar.gz" -C "$work" "$name"
   ;;
 MINGW*|MSYS*)
   mkdir -p "$work/$name"
   cp "$release/dt-office.exe" "$work/THIRD-PARTY.txt" LICENSE NOTICE LICENSE-UNICODE.txt "$work/$name/"
   cp rust/desktop/assets/NOTICE "$work/$name/FONT-NOTICE"
   tar.exe -acf "dist/$name-Windows-$arch.zip" -C "$(cygpath -w "$work")" "$name"
   ;;
 *) echo "Unsupported platform $os" >&2; exit 1;;
esac
