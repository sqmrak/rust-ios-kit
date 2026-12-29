# windows helpers

`scripts/windows_tools.sh` fills `x86_64/` in an msys2 ucrt64 shell, the release build does
this before packaging. it takes libimobiledevice, libirecovery, idevicerestore,
ideviceinstaller, ssh, sshpass and jq from msys2 and tsschecker from its release.
downloads use the [aria2 1.37.0 win64 build](https://github.com/aria2/aria2/releases/tag/release-1.37.0)
with WinTLS. the bundled `aria2c.exe` takes precedence over `PATH`.

[windows_firmware_tools.sh](../../scripts/windows_firmware_tools.sh) adds
the firmware tools. ipsw, hfsplus, dmg, ticket and validate come
from [daibutsuCFW](https://github.com/LukeZGD/daibutsuCFW), powdersn0w from
[powdersn0w_pub](https://github.com/LukeZGD/powdersn0w_pub) and
futurerestore 194 from [futurerestore](https://github.com/futurerestore/futurerestore).
kairos, reimagine, Kernel64Patcher, hacktivated, pwnagetool, asr64_patcher,
bspatch, img4, pzb and gaster are built from pinned commits. gaster and
pwnagetool reach a DFU device through libusb, which needs a WinUSB driver
for that device.

iBootPatch, iBootpatch2, iBoot64Patcher, Kernel64Patcher2, kerneldiff, sepfix,
dtpatcher, restoredpatcher, ipx_restored_patcher, libimg4_patcher, trustcache,
apfs-tool, ldid, irecoverycheck, KPlooshFinder and img4tool are absent. put
your own `.exe` files into `x86_64/` or add them to `PATH`.

direct USB access in normal mode needs Apple Mobile Device Support.
if detection fails, the kit runs `idevice_id -l` after the recovery check.
a failed query and an empty list are reported separately.

## forwarded usbmuxd

with an existing trusted usbmuxd tunnel on the same computer, pass
its loopback port when opening the window from PowerShell.

```powershell
.\rust-ios-kit-gui.exe --usbmuxd-port 19999
```

this sets `USBMUXD_SOCKET_ADDRESS=127.0.0.1:19999` for the device
helpers and iproxy. the port is for usbmuxd, not SSH. the kit does
not start a tunnel. keep the device in normal mode. if detection
fails, the kit skips local recovery and DFU detection. firmware restore
and recovery actions need a direct connection.

## mounts

install [WinFsp](https://winfsp.dev/) and [SSHFS-Win](https://github.com/winfsp/sshfs-win).
the kit looks for `sshfs.exe` in `%ProgramFiles%\SSHFS-Win\bin`, then on
`PATH`. the device needs SSH and SFTP. verify the host key and add it to
the SSHFS-Win client's known hosts before mounting. for USB the endpoint
is `[127.0.0.1]:6414`. check the key again when switching devices.

in **Data Management**, **Mount Device** selects `/var/mobile/Media` and
**Mount Device (Raw File System)** selects `/`. the kit picks a free
drive letter from Z down to D. leave the password empty for key login.
close open files before pressing **Stop**.

for a network mount choose **Continue Without a Device** and enter the
device IP when prompted. this path uses root on port 22 and skips USB.
