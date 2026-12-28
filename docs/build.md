# build and packages

## from a checkout

run these from the repository root with stable Rust, Cargo and make.
on Debian and Ubuntu the window build uses `libxkbcommon-dev`,
`libwayland-dev`, `libx11-dev` and `libgl1-mesa-dev`.

```bash
make release
./gui/target/release/rust-ios-kit-gui --no-device
```

`make build` puts the app under `gui/target/debug/`. `make check` builds the release app and runs
the [tests](testing.md). each crate has its own lockfile. building only
the root crate leaves the window untouched.

keep `resources/` and `bin/` together when moving a build. see
[asset lookup](data.md#asset-lookup) to run from another directory.

## one archive per host

`scripts/package.sh` takes the host, architecture and an optional output
directory. it packages the existing build. the architecture argument selects
the helpers and the filename, so build for that architecture first.

```bash
scripts/package.sh linux arm64
```

the default output is `dist/`. the script reads the version from the root
`Cargo.toml`. set `RIK_GUI_BINARY` for builds outside
the default release directory.

## Linux

the tarball includes `bin/linux/<arch>/`, `resources/` and `rust-ios-kit-gui`.
`install.sh` uses `~/.local` unless you set `PREFIX`. it installs the
app in `bin/` and the assets in `share/rust-ios-kit/` under that prefix.

the desktop entry and the Wayland app id both use `rust-ios-kit`. the
hicolor theme gets a scalable SVG and a 256 px PNG. `./install.sh --uninstall`
prints the paths to remove. it leaves the files in place.

## macOS

`scripts/package.sh macos arm64` puts `rust-ios-kit-gui` in
`rust-ios-kit.app/Contents/MacOS/`. the executable in `Info.plist` is
`rust-ios-kit-gui`. the tools, assets and `rust-ios-kit.icns` go in
`Contents/Resources/`. the script signs the app ad hoc with `codesign`
and creates the disk image with `hdiutil`.

## Windows

use a Visual Studio developer shell with the Windows SDK, or set `RC` to
the path of `rc.exe`. MinGW builds use `windres`. the GUI crate uses
[windows_icon.rs](../scripts/windows_icon.rs) to link the ICO into the EXE.

the [build workflow](../.github/workflows/build.yml) lists the MSYS2 UCRT64
packages. run `scripts/windows_tools.sh` in that shell before
`scripts/package.sh windows x86_64`. the zip includes the DLLs beside
the [Windows helpers](../bin/windows/README.md).
