# startup and ownership

[main.rs](../gui/src/main.rs) reads the [launch options](../src/options.rs).
it installs a `Frontend` and starts `app::run` on a worker thread.

## one session

1. [app.rs](../src/app.rs) configures the interface, finds the
   [asset directories](data.md) and selects the host tools.
2. `find_device` builds an `Entry` from the command line. `Detect::run`
   returns a [device](devices.md) or an error. a menu session can retry,
   continue without a device or exit.
3. [menu.rs](../src/menu.rs)
   creates a [Session](../src/session.rs). it borrows the paths, platform
   and toolbox and owns the device, options and restore target.
4. after a mode change, `Session::refresh` runs detection again. it supplies
   the previous product, board and ECID as fallbacks and sends the new
   device to the window.

the scratch directory belongs to `Scratch` in `app.rs`. the Linux
`Muxd` guard owns only a daemon it started. the macOS `FinderPause`
guard resumes the discovery agents on drop unless the user asked to
keep them stopped.

## a menu round trip

`ui::select_menu` receives the title, status lines and an ordered list
of choices.

in the window, [bridge.rs](../gui/src/bridge.rs) publishes a request and
waits on a condition variable. the window copies the state before drawing.
it can leave **Go Back** out of the grid because the arrow sends the index
of that same entry. the bridge checks the index before returning it to
the worker. closing the window wakes a worker waiting for an answer.

## running a helper

[tools.rs](../src/tools.rs) resolves the executable. [shell.rs](../src/shell.rs)
keeps the program, arguments, working directory, environment and input
bytes in `CommandSpec`. captured output goes back to the caller for
parsing. a long operation can stream its output to the log.

the window drains stdout and stderr separately. when the user confirms
**Stop**, the bridge asks the child to terminate on Unix and gives it
up to two seconds to exit. if necessary it kills the child and waits
for it. stopping a helper cannot undo writes already made to the device.
