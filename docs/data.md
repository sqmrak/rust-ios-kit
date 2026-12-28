# files on disk

## asset lookup

`RIK_ROOT` selects a folder containing `resources/` and `bin/`. without
it, [config.rs](../src/config.rs) looks for `resources/ssh_config` in
the following locations, in order.

1. the working directory
2. the directory of the executable
3. `../Resources/` relative to the executable
4. `../share/rust-ios-kit/` relative to the executable

a writable checkout or unpacked folder normally holds the downloads.
an app bundle or a read-only asset folder uses the user data directory.
an explicit `RIK_ROOT` also selects the working root, so it must be writable.

| host | user data directory |
| --- | --- |
| Linux | `$XDG_DATA_HOME/rust-ios-kit` or `~/.local/share/rust-ios-kit` |
| macOS | `~/Library/Application Support/rust-ios-kit` |
| Windows | `%APPDATA%\rust-ios-kit` |

## what to keep

| path under the working root | contents |
| --- | --- |
| `<product>_<version>_<build>_Restore.ipsw` | downloaded firmware |
| `saved/backups/<ecid>_<product>/<stamp>/` | full backups |
| `saved/shsh/` | SHSH files and raw dumps |
| `saved/shsh/baseband/` | tickets requested with the baseband serial |
| `saved/firmware/<product>/<build>/` | cached URL, SHA1 and firmware keys |
| `saved/<product>/` | manifests and device dumps |
| `saved/baseband/` | cached modem firmware |
| `saved/applications/` | exported apps |
| `saved/info/` | device and battery reports |
| `saved/gui.conf` | language, theme and animation settings |

**Data Management → Backup** pairs the device and asks `idevicebackup2`
for a full backup. if the ECID is unavailable the folder starts with
`unknown_`. the restore picker scans two levels under `saved/backups/`.
keep the parent folder and its dated subfolders together when moving a backup.
a folder can exist after a failed backup. check the tool result before erasing anything.

## separate directories

`RIK_BIN` and `RIK_RESOURCES` replace the two asset paths. `RIK_SAVED`
moves the whole `saved/` tree, including preferences. IPSWs still go
to the working root.

the default scratch directory is `tmp<pid>/`. the kit removes it when
the session ends. set `RIK_TMP` to a dedicated scratch directory to keep
intermediate files. use a separate directory for each run. tools can
replace files inside it.
