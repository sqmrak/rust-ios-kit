#!/usr/bin/env bash
# puts the firmware tools and patchers into the folder windows_tools.sh fills, run from there
# every download is pinned, by hash for a binary and by commit for a source
set -euo pipefail

dest="${1:?usage: windows_firmware_tools.sh <folder>}"
mkdir -p "$dest"
dest="$(cd "$dest" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"

fetch() {
    curl -fsSL --proto '=https' -o "$1" "$2"
    echo "$3  $1" | sha256sum -c -
}

checkout() {
    git init -q "$1"
    git -C "$1" fetch -q --depth 1 "https://github.com/$2" "$3"
    git -C "$1" checkout -q FETCH_HEAD
}

# msys2 builds published by the authors, their dlls are collected by the caller
fetch xpwn.zip https://github.com/LukeZGD/daibutsuCFW/releases/download/latest/xpwn_win.zip \
    c2143fc411f2c388d5a833c1d899b09295f35cf4701917cfbc1505a55b2e9bc0
unzip -q xpwn.zip xpwntool.exe ipsw.exe hfsplus.exe dmg.exe ticket.exe validate.exe -d "$dest"
fetch powder.zip https://github.com/LukeZGD/powdersn0w_pub/releases/download/latest/powdersn0w_win.zip \
    0cea603cdac732a7dcc86af455d6d768f725c10354833a159cacdeb053352914
unzip -q powder.zip powdersn0w_win.exe
cp powdersn0w_win.exe "$dest/powdersn0w.exe"
# the newest windows release, the kit leaves out the options it does not know
fetch futurerestore.zip https://github.com/futurerestore/futurerestore/releases/download/194/futurerestore-v194-windows.zip \
    1fbd547404adfeab96231ba88636d78e9ce786ff1a358deb5166b22f9467ac22
unzip -q futurerestore.zip futurerestore-v194.exe
cp futurerestore-v194.exe "$dest/futurerestore.exe"

# the builds above link against openssl 3, msys2 itself has moved on to 4
ssl=libopenssl-3.6.5-1-x86_64.pkg.tar.zst
fetch "$ssl" "https://repo.msys2.org/msys/x86_64/$ssl" \
    05f6cc946f0dde3aecc3632007fa1d874e40720226117b750327bc2a01846325
tar --zstd -xf "$ssl" usr/bin/msys-crypto-3.dll usr/share/licenses/libopenssl/LICENSE.txt
cp usr/bin/msys-crypto-3.dll "$dest/"
cp usr/share/licenses/libopenssl/LICENSE.txt "$dest/COPYING.openssl3"

# these need posix headers, so they are built against the msys runtime
msys=(env MSYSTEM=MSYS PATH=/usr/bin)

checkout iboot32 LukeZGD/iBoot32Patcher 1ff9bd14648efae691ed23ae0abb55a4635111e3
"${msys[@]}" gcc -O2 -w -D_GNU_SOURCE -Wno-int-conversion -Iiboot32 iboot32/src/*.c -o "$dest/iBoot32Patcher.exe"

checkout kernel64 LukeZGD/Kernel64Patcher 163481c337e70353e6b00b1538547f80be545e88
# the msys headers already have an addr_t of another type
sed -i 's/\baddr_t\b/pf_addr_t/g' kernel64/*.c
"${msys[@]}" gcc -O2 -w -D_GNU_SOURCE kernel64/Kernel64Patcher.c -o "$dest/Kernel64Patcher.exe"

checkout asr64 LukeZGD/asr64_patcher ee60c07d748caac176917cbebc378adb6c15d2c2
"${msys[@]}" gcc -O2 -w -D_GNU_SOURCE asr64/asr64_patcher.c -o "$dest/asr64_patcher.exe"

checkout nand evi0s/ios5nandpatcher 38a44214f050f42a5f537d00bb5576b96b29a7fd
"${msys[@]}" gcc -O2 -w -D_GNU_SOURCE nand/{main,common,iboot,kernel}.c -o "$dest/ios5nandpatcher.exe"

checkout bsdiff LukeZGD/bsdiff 93a8bd46232d3fdbcb1a2ebd3f5fd50a21cda387
"${msys[@]}" gcc -O2 -w -D_GNU_SOURCE bsdiff/bspatch/bspatch.c -o "$dest/bspatch.exe" -lbz2

checkout img4 LukeZGD/img4lib 687a6ac33a90186dc5efd3e516c954eadaac1b83
git -C img4 submodule update -q --init --depth 1 lzfse
(
    cd img4
    "${msys[@]}" gcc -O2 -w -D_GNU_SOURCE -I. -Ilzfse/src -DiOS10 -DDER_MULTIBYTE_TAGS=1 -DDER_TAG_SIZE=8 \
        '-D__unused=__attribute__((unused))' '-DERR_remove_state(x)=' img4.c lzss.c libDER/{DER_Encode,DER_Decode,oids}.c \
        libvfs/vfs_{file,mem,sub,enc,lzss,lzfse,img4}.c \
        lzfse/src/{lzfse_decode,lzfse_decode_base,lzfse_encode,lzfse_encode_base,lzfse_fse,lzvn_decode_base,lzvn_encode_base}.c \
        -o "$dest/img4.exe" -lcrypto
)

checkout libgeneral tihmstar/libgeneral 7b9aa03a9d25a98f1bcc0164affd722d5e0c275d
checkout fragmentzip tihmstar/libfragmentzip 9f3ece6eda898d5f24888767fda548c8b6cdb06f
checkout pzb tihmstar/partialZipBrowser 611a3dfa2c84281c32b947a739fb77f44408b8ac
# the autotools builds only fill in these two headers
sed 's/@LIBGENERAL_CLEANUP_IS_DISABLED@/0/' libgeneral/include/libgeneral/macros.h.in \
    > libgeneral/include/libgeneral/macros.h
touch pzb/pzb/config.h
flags=(-O2 -w -D_GNU_SOURCE -Ilibgeneral/include -Ifragmentzip/include -Ipzb/pzb
    '-DPACKAGE_NAME="pzb"' '-DVERSION_COMMIT_COUNT="0"' '-DVERSION_COMMIT_SHA="611a3df"')
"${msys[@]}" gcc "${flags[@]}" -c fragmentzip/libfragmentzip/libfragmentzip.c -o fragmentzip.o
"${msys[@]}" g++ -std=gnu++17 "${flags[@]}" fragmentzip.o pzb/pzb/{main,pzb}.cpp \
    libgeneral/libgeneral/exception.cpp -o "$dest/pzb.exe" -lcurl -lz

# libusb exists only for the native toolchain
checkout gaster LukeZGD/gaster f91d322e0feaf3ceb4f800b5ece8f0423d3f57dd
(
    cd gaster
    for name in payload_A9 payload_A7 payload_notA9 payload_notA9_armv7 \
        payload_handle_checkm8_request payload_handle_checkm8_request_armv7; do
        xxd -iC "$name.bin" "$name.h"
    done
    gcc -O2 -w -DHAVE_LIBUSB gaster.c lzfse.c -o "$dest/gaster.exe" -lusb-1.0 -lcrypto -pthread
)
