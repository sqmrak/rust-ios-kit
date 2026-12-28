# troubleshooting

## USB and pairing

if the kit opens **No Device Found**, unlock the device, accept the
trust prompt and choose **Try Again**. in recovery or DFU there is no
trust prompt. the kit looks for those modes through `irecovery`.

on Linux check whether `/var/run/usbmuxd` exists. the kit uses the running
daemon when the socket exists. otherwise it starts its bundled copy and
writes its output to `saved/usbmuxd.log`. `--disable-usbmuxd` skips that
startup. it leaves a running daemon alone.

if you see a product prompt, check whether you passed `--entry-device`.
a short report can omit `ProductType` even when the device is connected.
see [device detection](devices.md) for the second query and board lookup.

on macOS the kit pauses `AMPDevicesAgent`, `AMPDeviceDiscoveryAgent` and
`MobileDeviceUpdater` during a session. `--no-finder` or **Keep Finder
Disabled** leaves the agents paused on exit.

## missing files

if the kit cannot find `resources/`, check for `resources/ssh_config`
under the selected root. `RIK_BIN` points to the parent of the host
directories. the Linux helper path ends in `linux/<arch>/`, the macOS
path in `macos/`. see [files on disk](data.md) for overrides.

if a download repeatedly reports a SHA1 mismatch, check the file path
in the error. the downloader reuses a nonempty file. move that file
aside before retrying and keep verification enabled.

## reporting a problem

include the host OS, architecture, program version, menu path and the
first error from the helper. mention whether the device changed mode.
remove serial numbers, UDIDs, ECIDs, account details and private paths
from the log. keep backups, tickets and activation records private.
