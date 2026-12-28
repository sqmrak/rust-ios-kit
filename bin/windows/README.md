# windows helpers

`scripts/windows_tools.sh` fills `x86_64/` in an msys2 ucrt64 shell, the release build does
this before packaging. it takes libimobiledevice, libirecovery, idevicerestore,
ideviceinstaller, ssh, sshpass, jq and aria2 from msys2 and tsschecker from its release.

futurerestore, gaster and the ipsw tools (ipsw, xpwntool, hfsplus, img4, pzb, powdersn0w
and the patchers) have no usable windows build. put your own `.exe` files into `x86_64/`
or add them to `PATH`.

usb access needs apple mobile device support.
