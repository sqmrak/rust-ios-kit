# limits

## devices and builds

the menus cover older 32-bit and 64-bit devices. the 32-bit firmware
paths span iOS 3 through 10.3.4. the 64-bit paths start at iOS 7.
the available operations depend on the board and build. A12 and A13
have limited utilities and app support. restore and **Just Boot** for
those processors are absent.

a tethered restore leaves the device dependent on a computer for
later boots. keep the files needed for **Just Boot**.

## differences from Legacy iOS Kit

- the powdersn0w path with a base IPSW is incomplete. this includes
  multipart restores, the older iOS 4 flows, FourThree, DRA v6 and
  the iOS 5 NAND patch for later A5 devices. `--skip-first` is parsed
  but has no effect.
- some early 32-bit boards have no custom image builder here.
- the Apple TV path uses the older bootstrap and untether.
- plumesign accounts and sideloading are absent.
- the SSH ramdisk jailbreak does not perform hacktivation.

## Windows

the zip contains the helpers collected by
[windows_tools.sh](../scripts/windows_tools.sh). USB access also needs
Apple Mobile Device Support. the kit checks `bin/windows/<arch>/` first,
then `PATH`.

the archive lacks futurerestore, gaster, pzb and the custom firmware
builders and patchers. actions that depend on those tools cannot run
with the archive alone. the SSHFS mount entries are hidden on Windows.
see [Windows helpers](../bin/windows/README.md) for the list.
