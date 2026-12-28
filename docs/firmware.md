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
custom image, baseband and activation record choices. the 64-bit menu
has ticket and DFU options. these switches are separate from `gui.conf`.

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
