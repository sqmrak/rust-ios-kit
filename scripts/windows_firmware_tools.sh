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
unzip -q xpwn.zip ipsw.exe hfsplus.exe dmg.exe ticket.exe validate.exe -d "$dest"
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

# the msys headers already have an addr_t of another type
rename_addr() {
    find "$1" -name '*.[ch]' -exec sed -i 's/\baddr_t\b/pf_addr_t/g' {} +
}

checkout kernel64 justtestingafewthings/Kernel64Patcher 77e23e67e354273e48078b2a123090211127a955
rename_addr kernel64
"${msys[@]}" gcc -O2 -w -D_GNU_SOURCE kernel64/Kernel64Patcher.c -o "$dest/Kernel64Patcher.exe"

checkout kairos justtestingafewthings/kairos a07b691c4dc81b3524c7e713309f7715f413cce4
rename_addr kairos
(
    cd kairos
    # msys has no sys/syscall.h, the source only takes the darwin number of getpgid from it
    mkdir -p shim/sys
    echo '#define SYS_getpgid 151' > shim/sys/syscall.h
    "${msys[@]}" gcc -O2 -w -D_GNU_SOURCE -Ishim -Iinclude -Iarm32 -DNOT_DARWIN -Wno-multichar \
        main.c imageio.c arm32_dispatch.c arm32/{driver,finders,functions,patchers,nandchips,ppnpools}.c \
        dfuuart.c kaslr64.c watchkaslr.c watchimage.c watchpatch.c watchoptions.c \
        patchfinder64.c newpatch.c decoders.c instructions.c -o "$dest/kairos.exe"
)

checkout reimagine justtestingafewthings/reimagine 7e268451472e3ff73102b5c6443cd69cda982fde
(
    cd reimagine
    "${msys[@]}" gcc -O2 -w -std=c99 -D_GNU_SOURCE -DLODEPNG_NO_COMPILE_CPP -DLODEPNG_NO_COMPILE_DISK \
        -I. -Ivendor -Ivendor/bearssl/inc -Ivendor/bearssl/src \
        {main,helper,lzss,aes,des,sha,asr,container,common,rawdump,cli,codec,der,dt,ibootim}.c \
        {img3,img4,img4edit,keys,nor,plist,verify}.c vendor/*.c vendor/lzfse/*.c vendor/bearssl/src/*.c \
        -o "$dest/reimagine.exe"
)

checkout hacktivated justtestingafewthings/hacktivated 4c918d1e31f26bd650b543d4fb9c76d26be275d7
(
    cd hacktivated
    "${msys[@]}" gcc -O2 -w -D_GNU_SOURCE {main,macho,arm,native,legacy,six,mad,macho64,arm64,strat64,attributes}.c \
        -o "$dest/hacktivated.exe"
)

checkout asr64 LukeZGD/asr64_patcher ee60c07d748caac176917cbebc378adb6c15d2c2
"${msys[@]}" gcc -O2 -w -D_GNU_SOURCE asr64/asr64_patcher.c -o "$dest/asr64_patcher.exe"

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
checkout pwnagetool justtestingafewthings/pwnagetool d7e5eb980240086ae60cd4c593f66e64fce2bbe3
(
    cd pwnagetool
    # mingw lacks both, geteuid sits behind a macos only check that is never true here
    cat > mingw.h <<'SHIM'
#include <ctype.h>
#include <string.h>
#define geteuid() 0
static inline char *strcasestr(const char *text, const char *part) {
    size_t length = strlen(part);
    for (; *text; text++) {
        size_t i = 0;
        while (i < length && tolower((unsigned char)text[i]) == tolower((unsigned char)part[i])) i++;
        if (i == length) return (char *)text;
    }
    return length ? NULL : (char *)text;
}
SHIM
    gcc -O2 -w -std=gnu99 -include mingw.h -I/ucrt64/include/libusb-1.0 {pwnagetool,usb,dfu,config,checkm8_a8,exec,decrypt,boot,demote,postpwn,reset}.c \
        {external,legacy,checkm8_a6_a7,checkm8_8947_watch,sigpatch,pwnage2,payload,util,machook}.c \
        -o "$dest/pwnagetool.exe" -lusb-1.0 -pthread
)

checkout gaster LukeZGD/gaster f91d322e0feaf3ceb4f800b5ece8f0423d3f57dd
(
    cd gaster
    for name in payload_A9 payload_A7 payload_notA9 payload_notA9_armv7 \
        payload_handle_checkm8_request payload_handle_checkm8_request_armv7; do
        xxd -iC "$name.bin" "$name.h"
    done
    gcc -O2 -w -DHAVE_LIBUSB gaster.c lzfse.c -o "$dest/gaster.exe" -lusb-1.0 -lcrypto -pthread
)
