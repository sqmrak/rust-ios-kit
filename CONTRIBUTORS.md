# contributors

a change to the restore menu starts in [menu.rs](src/menu.rs). the
terminal and window both call it. a change to the way a card looks
usually stays in [gui/src](gui/src). the [build guide](docs/build.md)
covers the tools for each host.

## first run

```bash
make test
make release
./target/release/rust-ios-kit --no-device --old-menu
./gui/target/release/rust-ios-kit-gui --no-device
```

try the same menu in both programs. the numbered menu shows the order
the library sends. the window turns **Go Back** into the arrow at the
top left and leaves **Exit** to the window manager.

## follow one change

### a menu entry

start at `Session::main_menu` and follow the choice through `Session::open`.
put the condition for showing the entry beside the other choices. check
the required device mode again where the operation starts. an action
flag can reach the same operation without opening a menu.

keep the English label stable. add the translations to
[ui_ru.rs](src/ui_ru.rs) and [ui_zh.rs](src/ui_zh.rs). the window picks
a glyph in [icons.rs](gui/src/icons.rs). check that the bundled fonts
contain any new characters, especially in the Chinese subset.

extend [the menu walk](tests/menus.rs) with the choices a user makes.
include a way back. cancel a prompt and check which menu opens next.

### a device report

[device.rs](src/device.rs) reads the helper output.
[device_db.rs](src/device_db.rs) maps boards to products and supplies
a default board for a product. keep both directions in sync. a product
can have more than one board, so preserve the board reported over USB.

use short reports with invented identifiers in tests. the partial query
test in [host.rs](tests/host.rs) covers a successful command with missing
fields and a second command that can fail.

### a firmware change

follow the version and build from [ipsw.rs](src/ipsw.rs) to
[restore.rs](src/restore.rs). [bundle.rs](src/bundle.rs) writes the
firmware bundle. [custom.rs](src/custom.rs) prepares the inputs for the
builder. compare the affected plist with the fixtures in
[tests/bundle.rs](tests/bundle.rs) before changing an expected value.

### a helper

put host lookup in [platform.rs](src/platform.rs) and argument handling
in [tools.rs](src/tools.rs) or the caller that owns the command.
pass paths as separate arguments. check a failed launch, a nonzero exit
and a successful command with unusable output.

for a new binary, record its source in [bin/README.md](bin/README.md).
check its libraries from the unpacked archive. the Windows package has
a separate [collection script](scripts/windows_tools.sh).

## before sending a change

run `make check`. include the host, architecture, menu path and the
result you checked. for a window change, include a narrow and a wide
[screenshot](docs/testing.md#window). for a device change, say which
part ran on the host and which part ran over USB. leave personal logs,
backups, tickets, firmware and build output out of the patch.

## credits

[LukeZGD](https://github.com/LukeZGD) wrote
[Legacy iOS Kit](https://github.com/LukeZGD/Legacy-iOS-Kit).
its device tables, firmware layout and restore scripts are the reference
for this port. keep the upstream attribution with imported work.
