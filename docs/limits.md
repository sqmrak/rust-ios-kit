# limits

## devices and builds

the menus cover older 32-bit and 64-bit devices. the 32-bit firmware
paths span iOS 3 through 10.3.4. the 64-bit paths start at iOS 7.
the available operations depend on the board and build. A12 and A13
devices with a usbliter8 board have a tethered restore and **Just Boot**,
and fewer utilities than older devices.

a tethered restore leaves the device dependent on a computer for
later boots. keep the files needed for **Just Boot**.

## differences from Legacy iOS Kit

- powdersn0w with a base IPSW covers DRA v6. restores with saved base
  blobs, multipart restores, FourThree and DRA v6 to iOS 4.1 or 4.2 on the
  iPod touch 4 are absent. `--skip-first` is parsed but has no effect.
- some early 32-bit boards have no custom image builder here.

## Windows

the zip contains the helpers collected by
[windows_tools.sh](../scripts/windows_tools.sh). USB access also needs
Apple Mobile Device Support. the kit checks `bin/windows/<arch>/` first,
then `PATH`.

the archive lacks primepwn and the A12 and A13 patchers, so their
restore and **Just Boot** cannot run on Windows. futurerestore is release
194, which has no switches for pwned DFU restores or for skipping blob
checks. the kit stops when a restore needs one of them.
see [Windows helpers](../bin/windows/README.md) for the list.
