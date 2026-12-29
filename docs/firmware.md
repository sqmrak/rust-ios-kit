# firmware and SHSH

## download an IPSW

choose **Misc Utilities → IPSW Downloader** and enter the iOS version.
the downloader looks up the build for the product on ipsw.me, then
selects the IPSW source whose AppleDB device map includes that product.
the file goes to the [working root](data.md).

[ipsw.rs](../src/ipsw.rs) keeps the URL and available SHA1 in
`saved/firmware/<product>/<build>/`. a cached URL containing HTML or
missing the build id is discarded. the downloader reuses a nonempty
destination file. a new download goes to a `.part` file first.

a SHA1 mismatch stops verification. if there is no reference hash,
the kit warns and continues. beta builds skip the hash check. only
`IPSW SHA1sum matches` confirms a comparison succeeded.

## selecting a restore

**Restore/Downgrade** lists the latest image and OTA choices from the
device tables. **Enter iOS Version** checks the OTA entries first and
uses the firmware list for other versions. a version appearing in a
menu does not guarantee that Apple still signs the build.

**Select Local IPSW** reads `BuildManifest.plist` or, for older images,
`Restore.plist`. the archive must list the product in `SupportedProductTypes`
or identify it in `ProductType`. the version and build come from the plist.
renaming the archive cannot change its target.

**Restore Options** applies to the current session. the 32-bit menu includes
custom image, baseband and activation record choices. with the jailbreak on
it also picks Cydia, Melder, OpenSSH, stashing, hacktivation where the device
supports it and a folder of extra `.deb` files. **System Partition Size** adds
space to the system partition of a custom image. the 64-bit menu
has ticket and DFU options. these switches are separate from `gui.conf`.

**DRA v6 (any iOS)** appears for the iPad 2 (iPad2,1 to iPad2,3), iPhone 4S
and iPod touch 4. it builds an image of the chosen version over a base
system, iOS 6.1.3 on A5 and 6.1.6 on the iPod touch 4, and restores it with
a ticket of that base. the range is 4.3 to 9.3.x, from 5.0 on the iPhone 4S
and up to 6.1.x on the iPod touch 4. [powder.rs](../src/powder.rs) holds it.

A12 and A13 devices offer **Tethered Restore** for 14.0 to 17.7, from 16.0
on A13. it needs a usbliter8 board, the target IPSW and the newest signed
IPSW as the base. the boot files go to `saved/<product>/boot_<version>_<build>/`
and **Just Boot** needs them after every restart.

with **Jailbreak Option** on, the Apple TV 2 and 3 get a jailbroken image for
iOS 5 to 8, except 7.1.2 on the Apple TV 2.

before confirming an erase, check the version, build, local path and ECID
shown in the review. **Data Management → Restore** is a different operation.
it reads a backup made by `idevicebackup2`.

## tickets

**Save SHSH Blobs** can request a ticket for a release. **Onboard Blobs**
reads from the connected device. **Cydia Blobs** appears for 32-bit
devices. **Convert Raw Dump** asks for the version and build recorded
in the dump.

[shsh.rs](../src/shsh.rs) looks for nonempty `.shsh` and `.shsh2` files.
the saved ticket lookup uses the ECID, product, board, version and build.
keep the original filenames when moving the directory. a ticket belongs
to one device. it contains no app data or photos.

firmware keys are separate. [keys.rs](../src/keys.rs) reads `keys.json`
from the build directory or fetches it from a pinned revision of
Legacy iOS Kit Keys. it rejects a mismatched build id and filenames
containing directory separators.

## custom images

custom images carry `lik_metadata.txt`, the record Legacy iOS Kit reads in
**Restore Custom IPSW**. the loaders and payloads inside are built with
kairos, reimagine and the patchers listed in [binary sources](../bin/README.md).

## several devices

with more than one device connected, rust-ios-kit asks which one to use at
start. `--ecid` and `--udid` pick it from the command line. the helpers are
then limited to that device.
