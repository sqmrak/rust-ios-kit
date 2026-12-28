#!/usr/bin/env bash
# collects the windows helpers with their dll closure into bin/windows/x86_64
# runs in an msys2 ucrt64 shell with the packages listed in .github/workflows/build.yml installed
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
dest="${1:-$root/bin/windows/x86_64}"
[[ -d /ucrt64/bin ]] || { echo "run this in an msys2 ucrt64 shell" >&2; exit 1; }
mkdir -p "$dest"

native=(idevice_id idevicebackup2 idevicediagnostics ideviceenterrecovery ideviceinfo idevicepair
    idevicesyslog ideviceinstaller irecovery iproxy inetcat plistutil jq)
for name in "${native[@]}"; do
    cp "/ucrt64/bin/$name.exe" "$dest/"
done
# the msys2 package installs it under the target triple
cp /ucrt64/bin/x86_64-w64-mingw32-idevicerestore.exe "$dest/idevicerestore.exe"
# sshpass drives ssh through a pty, both have to come from the msys runtime
for name in ssh scp sshpass; do
    cp "/usr/bin/$name.exe" "$dest/"
done

# the msys2 build loads legacy.dll at runtime, outside the PE import table
aria=aria2-1.37.0-win-64bit-build1
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl -fsSL --proto '=https' -o "$work/aria.zip" \
    "https://github.com/aria2/aria2/releases/download/release-1.37.0/$aria.zip"
echo "67d015301eef0b612191212d564c5bb0a14b5b9c4796b76454276a4d28d9b288  $work/aria.zip" | sha256sum -c -
unzip -q "$work/aria.zip" "$aria/aria2c.exe" "$aria/COPYING" -d "$work"
cp "$work/$aria/COPYING" "$dest/COPYING.aria2"
cp "$work/$aria/aria2c.exe" "$dest/aria2c.exe"

# tsschecker is not packaged by msys2, the official build is pinned by hash
curl -sSfL --proto '=https' -o "$dest/tsschecker.exe" \
    https://github.com/1Conan/tsschecker/releases/download/450/tsschecker_win_x86_64.exe
echo "b9818cc9e95db4cdc187cdbd1e4ed000172f03c4111d57465554c35187d5afb6  $dest/tsschecker.exe" | sha256sum -c -

"$root/scripts/windows_firmware_tools.sh" "$dest"

# ldd can resolve imports against the running msys shell instead of the staged files
queue=("$dest"/*.exe)
for ((i = 0; i < ${#queue[@]}; i++)); do
    imports=$(objdump -p "${queue[i]}" | awk '/DLL Name:/ {print $3}')
    while IFS= read -r dll; do
        [[ -n "$dll" && ! -f "$dest/$dll" ]] || continue
        [[ "$dll" =~ ^[a-zA-Z0-9._+-]+[.][dD][lL][lL]$ ]] || { echo "unexpected import: $dll" >&2; exit 1; }
        for dir in /ucrt64/bin /usr/bin; do
            if [[ -f "$dir/$dll" ]]; then
                cp "$dir/$dll" "$dest/"
                queue+=("$dest/$dll")
                break
            fi
        done
        # an msys or mingw library that is nowhere would only show up on the user's machine
        if [[ ! -f "$dest/$dll" && "$dll" =~ ^(msys-|lib) ]]; then
            echo "missing $dll, needed by ${queue[i]##*/}" >&2
            exit 1
        fi
    done <<< "$imports"
done

{
    echo "helpers built by msys2 (https://packages.msys2.org) and by 1Conan/tsschecker release 450"
    echo "$aria https://github.com/aria2/aria2/releases/tag/release-1.37.0"
    echo "xpwn and powdersn0w tools by the daibutsuCFW and powdersn0w_pub releases, futurerestore release 194"
    echo "patchers, img4, pzb and gaster are built from the commits in scripts/windows_firmware_tools.sh"
    echo "package sources and licenses are published next to each package"
    pacman -Q | grep -E 'libimobiledevice|libirecovery|idevicerestore|ideviceinstaller|libusbmuxd|libplist|openssl|libzip|curl|jq|libusb|openssh|sshpass|msys2-runtime'
} > "$dest/SOURCES.txt"

echo "$dest"
