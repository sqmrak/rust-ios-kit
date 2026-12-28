#!/usr/bin/env bash
# packs the release binaries with resources and helpers into one archive per platform
# usage: scripts/package.sh linux|macos|windows x86_64|arm64 [out-dir]
# every run stages into a new folder under out-dir/stage
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
[[ $# -ge 2 && $# -le 3 ]] || { echo "usage: $0 linux|macos|windows x86_64|arm64 [out-dir]" >&2; exit 2; }
os="$1"
arch="$2"
out="${3:-$root/dist}"
case "$arch" in x86_64 | arm64) ;; *) echo "unknown architecture $arch" >&2; exit 2 ;; esac

suffix=""
[[ "$os" == windows ]] && suffix=".exe"
cli="${RIK_CLI_BINARY:-$root/target/release/rust-ios-kit$suffix}"
gui="${RIK_GUI_BINARY:-$root/gui/target/release/rust-ios-kit-gui$suffix}"
[[ -f "$cli" ]] || { echo "missing $cli, run cargo build --release" >&2; exit 1; }
[[ -f "$gui" ]] || { echo "missing $gui, run cargo build --release in gui/" >&2; exit 1; }

version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)"
name="rust-ios-kit-v$version-$os-$arch"
mkdir -p "$out/stage"
out="$(cd "$out" && pwd)"
stage="$(mktemp -d "$out/stage/XXXXXX")"

licenses() {
    mkdir -p "$1/licenses"
    cp "$root/gui/assets/LICENSE-noto" "$root/gui/assets/LICENSE-rubik" "$root/gui/assets/LICENSE-material-icons" "$1/licenses/"
    cp "$root/gui/assets/shapes/LICENSE" "$1/licenses/LICENSE-material-shapes"
}

case "$os" in
linux)
    dir="$stage/$name"
    mkdir -p "$dir/bin/linux"
    cp "$cli" "$gui" "$root/LICENSE" "$root/README.md" "$dir/"
    cp -R "$root/resources" "$dir/"
    cp -R "$root/bin/linux/$arch" "$dir/bin/linux/"
    install -m 755 "$root/gui/packaging/install-linux.sh" "$dir/install.sh"
    cp "$root/gui/packaging/rust-ios-kit.desktop.in" "$root/gui/assets/icon-256.png" "$root/gui/assets/icon.svg" "$dir/"
    licenses "$dir"
    tar -C "$stage" -czf "$out/$name.tar.gz" "$name"
    echo "$out/$name.tar.gz"
    ;;
windows)
    dir="$stage/$name"
    mkdir -p "$dir/bin/windows/$arch"
    cp "$cli" "$gui" "$root/LICENSE" "$root/README.md" "$dir/"
    cp -R "$root/resources" "$dir/"
    for tool in idevicerestore irecovery ideviceinfo; do
        [[ -f "$root/bin/windows/$arch/$tool.exe" ]] || { echo "missing $tool.exe, run scripts/windows_tools.sh" >&2; exit 1; }
    done
    cp "$root/bin/windows/README.md" "$dir/bin/windows/"
    cp -R "$root/bin/windows/$arch/." "$dir/bin/windows/$arch/"
    licenses "$dir"
    # zip tools add to an existing archive, so build a new one and move it over
    if command -v 7z >/dev/null; then
        (cd "$stage" && 7z a -tzip -bd "$name.zip" "$name" >/dev/null)
    else
        (cd "$stage" && zip -qr "$name.zip" "$name")
    fi
    mv -f "$stage/$name.zip" "$out/$name.zip"
    echo "$out/$name.zip"
    ;;
macos)
    app="$stage/image/rust-ios-kit.app/Contents"
    mkdir -p "$app/MacOS" "$app/Resources/bin"
    cp "$cli" "$gui" "$app/MacOS/"
    cp -R "$root/resources" "$app/Resources/"
    cp -R "$root/bin/macos" "$app/Resources/bin/"
    cp "$root/gui/assets/icon.icns" "$app/Resources/rust-ios-kit.icns"
    cp "$root/LICENSE" "$root/README.md" "$app/Resources/"
    licenses "$app/Resources"
    # both macOS bundle version fields take the numeric part
    sed "s/@VERSION@/${version%%[-+]*}/g" "$root/gui/packaging/Info.plist.in" > "$app/Info.plist"
    codesign --force --deep --sign - "$stage/image/rust-ios-kit.app"
    ln -s /Applications "$stage/image/Applications"
    hdiutil create -volname rust-ios-kit -srcfolder "$stage/image" -ov -format UDZO "$out/$name.dmg" >/dev/null
    echo "$out/$name.dmg"
    ;;
*)
    echo "unknown platform $os" >&2
    exit 2
    ;;
esac
