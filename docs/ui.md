# the window and terminal

## window

the top left shows rust-ios-kit on the main screen and the current
section beside the back arrow on other screens. the controls on the
right open the log, toggle motion, switch themes and choose a language.
when a title has less than 160 points beside the controls it moves
to the next line.

use the arrow keys to move between cards, Enter to open one and Esc
to go back. a file prompt takes a path, a file from **Browse** or a file
dropped on the window. an interactive SSH session needs a terminal.

at 900 points wide the device picture gets a column. below that width
the picture moves above the menu if the window is at least 660 points
tall. the side panel opens by default at 1100 points. in a narrow window
the log opens below the menu.

the log keeps the last 2,000 lines. a progress update replaces the
previous progress line. save the log before closing the window if you
need it later. check it for device identifiers before sharing it.

## language

the globe lists English, Русский and 简体中文. the window writes
`language=en`, `language=ru` or `language=zh` to `saved/gui.conf`
alongside `dark` and `motion`. older files with `russian=true` or
`russian=false` still load.

`--lang` takes precedence over the saved value at startup. without a
saved choice or flag, the first nonempty value of `LC_ALL`, `LC_MESSAGES`
and `LANG` supplies the language. an unknown locale falls back to English.
external tools print their own messages.

## terminal

| key | action |
| --- | --- |
| ↑ or ↓ | move between rows |
| Home or End | jump to the first or last row |
| 1 to 9 | highlight that row |
| Enter | choose the highlighted row |
| Esc | go back, exit or answer No when offered |
| F2 | cycle through the three languages |
| F3 | edit colors when color is enabled |

in the color editor, choose a role and press Enter. type six hex digits,
then press Enter to apply. Delete resets the role. Esc returns to the menu.
changes made here last for the session.

```bash
./target/release/rust-ios-kit --no-device --lang=ru --tui-colors='accent=#FAB387'
```

`--tui-colors` takes precedence over `RIK_TUI_COLORS`. separate
`background`, `accent`, `text` and `selection-text` assignments with commas.
`selection` is the old name for `accent`. `--no-color` disables color
and `--no-animation` disables the selection transition.

use `--old-menu` for numbered prompts. redirected input or output also
selects this mode. menu numbers depend on the connected device.
