# tests

## host

`make test` runs `cargo test` at the root and `cargo test --release`
in `gui/`. `make check` also builds both release programs. the default
suite needs the checkout's resources. it leaves the network probes
and the stock IPSW build out.

| change | focused check |
| --- | --- |
| USB reports and partial replies | `cargo test --test host detects_product` |
| archive metadata and command line | `cargo test --test host` |
| menu choices and cancellation | `cargo test --test menus` |
| firmware and ramdisk selection | `cargo test --test restore_plan` |
| generated plist contents | `cargo test --test bundle` |
| window requests and child processes | `cargo test --manifest-path gui/Cargo.toml --release bridge::tests` |

the menu test installs one scripted frontend for the process. it runs
the same menu code as the window. the bundle tests compare parsed plists
with fixtures from Legacy iOS Kit, so dictionary order can change without
changing the result.

## window

run these after `make release` in a graphical session.

```bash
RIK_GUI_SHOT=main.png RIK_GUI_SHOT_STEPS="light,en,size=1100x720" \
    ./gui/target/release/rust-ios-kit-gui --no-device

RIK_GUI_SHOT=section.png RIK_GUI_SHOT_STEPS="pick=Misc Utilities,dark,ru,size=640x600" \
    ./gui/target/release/rust-ios-kit-gui --no-device
```

`pick=` matches the English entry even when the interface is translated.
steps can also select `zh` or open the log with `log`. the window waits
until the requested menu entry appears. an unavailable entry leaves it
waiting. the window closes after saving the image.

check the title against the left edge, the back arrow in a section and
the toolbar at the right. the window manager can override the requested
size. check the actual image dimensions.

## optional probes

```bash
cargo test --test network -- --ignored --skip builds_a_custom_ipsw_from_a_stock_one
```

these tests use live firmware lists, release metadata, firmware keys
and a build manifest. the cache can satisfy some requests. use an
empty `RIK_SAVED` directory when checking a first download.

the remaining ignored test builds a custom image. `RIK_TEST_IPSW` must
point to the stock IPSW for the product and build in
[network.rs](../tests/network.rs). the test prints the output path.

## device checks

a matching fixture checks the plan. a device run also needs the expected
mode transition and a result from the helper. for a backup, check that
the new directory appears in the restore picker. for an exported report,
open the file and check its contents. keep private values out of the report.
