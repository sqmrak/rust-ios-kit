# rust-ios-kit

<p align="center">
  <img src="docs/banner.png" alt="rust-ios-kit in dark mode with device details, the main menu and the log">
</p>

a Rust port of [Legacy iOS Kit](https://github.com/LukeZGD/Legacy-iOS-Kit)
for older iOS devices. restore or downgrade iOS, save SHSH blobs, boot an
SSH ramdisk, install apps and make backups.

## which build

| host | architecture | download |
| --- | --- | --- |
| Linux | x86_64, arm64 | `.tar.gz` |
| macOS | x86_64, arm64 | `.dmg` |
| Windows | x86_64 | `.zip` |

on Linux unpack the archive and run `./install.sh` from its folder.
this adds rust-ios-kit to the application menu. you can also run
`./rust-ios-kit-gui` straight from the unpacked folder.

on macOS drag the app to Applications. on Windows extract the whole zip
and open `rust-ios-kit-gui.exe`. direct USB access needs Apple Mobile Device
Support. for an existing local tunnel see [forwarded usbmuxd](bin/windows/README.md#forwarded-usbmuxd).
[network mounts](bin/windows/README.md#mounts) use WinFsp and SSHFS-Win.
read the [Windows limits](docs/limits.md#windows) before
choosing a restore method.

## first run

connect the device and open rust-ios-kit. in normal mode unlock it and
trust the computer if iOS asks. the window shows the model, mode and
ECID when available. if you plugged it in after launch, choose **Try Again**.

- **Useful Utilities** has the DFU helper, SSH ramdisk, console and Linux udev rules.
  the ramdisk jailbreak can also hacktivate the device.
- **Misc Utilities** has device and battery reports, pairing and the IPSW downloader.
- **App Management** lists installed apps, installs IPA files and exports apps
  from a jailbroken device.
- **Sideload IPA** signs an IPA with an Apple ID through plumesign and installs
  it on iOS 6 or newer. plumesign is downloaded on first use and checked
  against a pinned digest.
- **Data Management** has backups, backup encryption, SSH and mounts.
- **Save SHSH Blobs** keeps tickets in `saved/shsh/`.
- **Restore/Downgrade** lists releases for the connected device and accepts a local IPSW.

the choices depend on the device, iOS version and boot mode. **a firmware
restore erases the device.** make a backup first. to get an IPSW without
starting a restore, use **Misc Utilities → IPSW Downloader**.

open the globe for English, Русский or 简体中文.

## build

use stable Rust and Cargo. the [build guide](docs/build.md) lists the
host packages.

```bash
make check
./gui/target/release/rust-ios-kit-gui --no-device
```

## inside rust-ios-kit

- [the window](docs/ui.md), [device detection](docs/devices.md)
- [firmware and SHSH](docs/firmware.md), [backups and files on disk](docs/data.md)
- [limits](docs/limits.md), [troubleshooting](docs/debug.md)
- [startup and ownership](docs/architecture.md), [build and packages](docs/build.md)
- [tests](docs/testing.md), [working on rust-ios-kit](CONTRIBUTORS.md)

## thanks

thanks to [LukeZGD](https://github.com/LukeZGD), the author of
[Legacy iOS Kit](https://github.com/LukeZGD/Legacy-iOS-Kit). the device
tables, firmware bundles, patches and tool layout in this port come from
his work. the firmware keys come from
[Legacy iOS Kit Keys](https://github.com/LukeZGD/Legacy-iOS-Kit-Keys).
pwnagetool, reimagine, kairos, hacktivated and the newer Kernel64Patcher are by
[justtestingafewthings](https://github.com/justtestingafewthings).

the [binary sources](bin/README.md) list the projects behind the bundled tools.

## license

rust-ios-kit is free software under the GNU General Public License version 3.
see [LICENSE](LICENSE). the bundled tools, fonts and artwork have their own licenses.
