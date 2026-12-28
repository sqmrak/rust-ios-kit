#!/usr/bin/env bash
# collects the windows helpers with their dll closure into bin/windows/x86_64
# runs in an msys2 ucrt64 shell with the packages listed in .github/workflows/build.yml installed
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
dest="${1:-$root/bin/windows/x86_64}"
[[ -d /ucrt64/bin ]] || { echo "run this in an msys2 ucrt64 shell" >&2; exit 1; }
mkdir -p "$dest"

native=(idevice_id idevicebackup2 idevicediagnostics ideviceenterrecovery ideviceinfo idevicepair
    idevicesyslog ideviceinstaller irecovery iproxy inetcat plistutil jq aria2c)
for name in "${native[@]}"; do
    cp "/ucrt64/bin/$name.exe" "$dest/"
done
# the msys2 package installs it under the target triple
cp /ucrt64/bin/x86_64-w64-mingw32-idevicerestore.exe "$dest/idevicerestore.exe"
# sshpass drives ssh through a pty, both have to come from the msys runtime
for name in ssh scp sshpass; do
    cp "/usr/bin/$name.exe" "$dest/"
done

# tsschecker is not packaged by msys2, the official build is pinned by hash
curl -sSfL --proto '=https' -o "$dest/tsschecker.exe" \
    https://github.com/1Conan/tsschecker/releases/download/450/tsschecker_win_x86_64.exe
echo "b9818cc9e95db4cdc187cdbd1e4ed000172f03c4111d57465554c35187d5afb6  $dest/tsschecker.exe" | sha256sum -c -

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
    done <<< "$imports"
done

{
    echo "helpers built by msys2 (https://packages.msys2.org) and by 1Conan/tsschecker release 450"
    echo "package sources and licenses are published next to each package"
    pacman -Q | grep -E 'libimobiledevice|libirecovery|idevicerestore|ideviceinstaller|libusbmuxd|libplist|openssl|libzip|curl|jq|aria2|openssh|sshpass|msys2-runtime'
} > "$dest/SOURCES.txt"

echo "$dest"
