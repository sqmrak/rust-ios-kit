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

# dlls of the msys2 roots go next to the programs, windows supplies the rest
ldd "$dest"/*.exe | awk '$3 ~ "^/(ucrt64|usr)/bin/" { print $3 }' | sort -u | while read -r dll; do
    cp "$dll" "$dest/"
done

{
    echo "helpers built by msys2 (https://packages.msys2.org) and by 1Conan/tsschecker release 450"
    echo "package sources and licenses are published next to each package"
    pacman -Q | grep -E 'libimobiledevice|libirecovery|idevicerestore|ideviceinstaller|libusbmuxd|libplist|openssl|libzip|curl|jq|aria2|openssh|sshpass|msys2-runtime'
} > "$dest/SOURCES.txt"

# openssh exits with 255 for -h even when the binary loads correctly
"$dest/ssh.exe" -V
"$dest/sshpass.exe" -V

for tool in idevicerestore irecovery ideviceinfo tsschecker; do
    "$dest/$tool.exe" -h > /dev/null 2>&1 || status=$?
    # reject shell launch errors and crashes even if help normally exits nonzero
    [[ ${status:-0} -lt 126 ]] || { echo "$tool.exe does not start" >&2; exit 1; }
    status=0
done
echo "$dest"
