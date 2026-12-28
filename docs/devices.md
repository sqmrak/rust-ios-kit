# device detection

## normal mode

`Detect::run` in [device.rs](../src/device.rs) first runs `ideviceinfo -s`.
a successful query can return the board and ECID without the product type.
if a field is missing, the kit asks for the full report. it passes the UDID
from the first reply to `ideviceinfo -u` when available. values from the
first reply take precedence over the second.

if the short query fails, the kit tries `ideviceinfo` on its own. if both
queries fail, it looks for a device in recovery, DFU or WTF mode.

## product and board

`ProductType` identifies the firmware family. `HardwareModel` identifies
the board. several boards can share one product type. the kit lowercases
the board name and removes the trailing `ap` before looking it up in
[device_db.rs](../src/device_db.rs).

when the product is missing, a known board can supply it. the manual
prompt remains for an unknown product or an explicit `--entry-device`.
in recovery and DFU the kit reads `PRODUCT`, `MODEL` and `ECID` from
`irecovery -q`. the manual ECID prompt expects decimal digits.

## without a device

`--no-device` skips the USB lookup. to download firmware for a particular
product, pass its product type as well.

```bash
./target/release/rust-ios-kit --no-device --device="$PRODUCT"
```

set `PRODUCT` to the identifier shown by the kit. `--model` supplies the
board and `--ecid` supplies the chip id when an operation needs them.
the gallery in the window only changes the picture and model details.

## DFU

the guide under the main menu shows the button layout. the timed helper
uses the current mode too. [dfu.rs](../src/dfu.rs) gives each step its
label and duration. some steps restart the device while the buttons
are held. the terminal and the window use the same countdown.

if detection fails, see [USB and pairing](debug.md#usb-and-pairing).
