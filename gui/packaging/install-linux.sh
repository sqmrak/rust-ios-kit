#!/usr/bin/env bash
# installs the unpacked release into a prefix, ~/.local by default. saved/ is never touched
# usage: ./install.sh [--uninstall]
set -euo pipefail

source_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
prefix="${PREFIX:-${HOME:?}/.local}"
share="$prefix/share/rust-ios-kit"
desktop="$prefix/share/applications/rust-ios-kit.desktop"
icon="$prefix/share/icons/hicolor/256x256/apps/rust-ios-kit.png"
scalable="$prefix/share/icons/hicolor/scalable/apps/rust-ios-kit.svg"

if [[ "${1:-}" == "--uninstall" ]]; then
    echo "delete these files to uninstall, downloads and blobs are in $share/saved:"
    printf '  %s\n' "$prefix/bin/rust-ios-kit" "$prefix/bin/rust-ios-kit-gui" "$share/resources" "$share/bin" "$desktop" "$icon" "$scalable"
    exit 0
fi
[[ $# -eq 0 ]] || { echo "usage: $0 [--uninstall]" >&2; exit 2; }
for input in rust-ios-kit rust-ios-kit-gui resources bin icon-256.png icon.svg rust-ios-kit.desktop.in; do
    [[ -e "$source_dir/$input" ]] || { echo "missing $input next to the installer" >&2; exit 1; }
done

mkdir -p "$share/resources" "$share/bin" "$prefix/bin" "$(dirname "$desktop")" "$(dirname "$icon")" "$(dirname "$scalable")"
# an update copies over the old files
cp -R "$source_dir/resources/." "$share/resources/"
cp -R "$source_dir/bin/." "$share/bin/"
install -m 755 "$source_dir/rust-ios-kit" "$source_dir/rust-ios-kit-gui" "$prefix/bin/"
install -m 644 "$source_dir/icon-256.png" "$icon"
install -m 644 "$source_dir/icon.svg" "$scalable"
sed "s|@BIN@|\"$prefix/bin/rust-ios-kit-gui\"|" "$source_dir/rust-ios-kit.desktop.in" > "$desktop"
echo "installed into $prefix, run rust-ios-kit-gui or rust-ios-kit"
