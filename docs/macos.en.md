# AxRime on macOS

English · [简体中文](macos.md)

## Installation and upgrades

AxRime requires macOS 13 or later. Open the `.pkg` for your Mac's architecture and follow the Installer prompts. To upgrade, run the newer `.pkg` over the existing installation. Upgrades keep your settings, imported dictionaries, personal entries, and learned frequencies. The package places `AxRime.app` in `/Library/Input Methods` and attempts to register the input sources in both the system and the current desktop session. On upgrade, it restarts AxRime if it is running in that session.

1. Open **System Settings → Keyboard**. Under **Text Input**, click **Edit**, then `+`.
2. Choose **Chinese, Simplified**, add **AxRime - Pinyin**, and click **Done**. Select it from the input menu in the menu bar.
3. In a new TextEdit document, type `nihao`. The composition should appear at the insertion point and the candidate list should show `你好`. Press Space to commit it. Then type `hao` and click `好` to try mouse selection.

If AxRime is missing from the list, reopen Keyboard settings. If it is still missing, or if you can select it after upgrading but typing produces no composition or candidates, log out of macOS and log back in.

To build a local installer from source, run `sh scripts/package-macos.sh` from the repository root. The resulting `.pkg` is in `target/`.

## Uninstalling and keeping your data

1. Switch to another input source. In **System Settings → Keyboard → Text Input → Edit**, select each AxRime input source you added, click `−`, then click **Done**.
2. In Finder, press `⌘⇧G` and enter `/Library/Input Methods`. Move `AxRime.app` to the Trash. macOS may ask for administrator authorization. If you also installed a development copy by hand, remove that copy from `~/Library/Input Methods`.
3. If AxRime still appears in the input menu, log out of macOS and log back in.

Your profile is stored in `~/Library/Application Support/AxRime` by default. It contains your settings, imported dictionaries, personal entries, and learned frequencies. Keep the directory to reuse your data after reinstalling. To remove your data too, back up the directory and then move it to the Trash. If you set `AXRIME_CONFIG_FILE`, check that path and the AxRime files alongside it.

After removing the app, you can optionally clear the Installer receipts. `pkgutil --forget` only removes the receipt. Run `pkgutil --pkgs | grep -i axrime` first and use the commands for the receipts listed on your Mac.

```sh
sudo pkgutil --forget im.axrime.inputmethod.AxRime.pkg
sudo pkgutil --forget im.axrime.inputmethod.pkg  # Only if the legacy receipt is present
```

## Pinyin and settings

- Use `-` or Page Up for the previous candidate page and `=` or Page Down for the next. Long candidates wrap to fit the window.
- Highlight a candidate with the arrow keys and press Ctrl+Delete to remove the matching personal entry and learned frequency. The composition and confirmed segments stay in place and candidates update immediately. Built-in entries remain available.
- During composition, Return commits the confirmed text and remaining raw letters. Space selects the highlighted candidate. When the composition is empty, Return goes to the app.
- In Pinyin mode, press and release either Shift key on its own to toggle between Chinese and English. `中` or `A` appears briefly near the insertion point. Switching to English commits the composition as typed. Shortcuts such as Shift+A keep their usual behavior.
- Full Pinyin can look up English words alongside Chinese. Try `macmini` or `macmin` for `Mac mini`, or `woyong'macmini'` for `我用 Mac mini`. Wrap a custom English segment in apostrophes, as in `woyong'foobar'fenxishuju`. See [English dictionary setup (Chinese)](settings.md#英文词库).
- For emoji candidates, try `kaixin` or `kx`. AxRime uses a [bundled keyword table (Chinese)](../assets/dictionaries/README.md#emoji-词表). It uses Apple Color Emoji first, with Noto Color Emoji as a fallback. The app menu's **Edit → Emoji & Symbols** opens the macOS Character Viewer.
- In Pinyin mode, enter `u+` and a hex code point to insert a character. Try `u+30ede` for 𰻞, `u+28ff` for ⣿, or `u+e0b0` for a Powerline separator. See the [bundled fonts, coverage and licenses](../assets/fonts/README.md).

With AxRime selected, open the input menu and choose **Open AxRime Settings…**. Choose **Done** or **Save and finish** in the browser to close the settings service. Use the candidate-window appearance controls to change how candidate numbers align with wrapped text. Saved settings apply when you start composing again.

Under **Pinyin dictionary**, choose **Add dictionary files…**, select the `.dict.yaml` file and any referenced tables, then choose **Import and activate**. AxRime compiles the files to `.axdict` and uses the result for the next composition after loading. You can export the imported dictionary back to YAML or restore the built-in dictionary from the same section. To have AxRime reread the Pinyin and English dictionaries, choose **Redeploy** in the input menu. See the [Settings guide (Chinese)](settings.md) for backup and migration details.

For the terminal command `axrime`, see [installing the separate CLI](../README.md#command-line-tool).

## German and Korean

For German, add **AxRime - German** under **German** in the input source picker. It uses the macOS German keyboard layout. Type `straße` or `strasse` and select a candidate with its number key or the mouse. Space commits the original spelling and inserts a space. Use Page Up and Page Down to switch pages. A `german.dict.yaml` beside your config file overrides the default dictionary. Its tab-separated columns are word, code, and weight. Codes can include `ä ö ü ß`, and a word can also have an ASCII code. Dictionary updates apply at the next composition.

For Korean, add **AxRime - Korean (2-Set)** under **Korean**. Use the standard two-set layout. For example, `gksrmf` composes `한글`. Typing the next syllable may commit the preceding one while keeping the new syllable inline. Backspace undoes the latest letter, Space commits and inserts a space, and Return commits the current syllable.

## Japanese

Add **AxRime - Japanese** under **Japanese** in the input source picker. Type romaji to compose hiragana inline.

| Keys | Output |
| --- | --- |
| `konnichiha` → Return | こんにちは |
| `nihongo` → Space → Return | 日本語 |
| `ko-hi-` → Space → Space → Return | コーヒー |

Space opens the candidate window. Press Space or an arrow key to change the selection. Use Page Up and Page Down for more candidates, Return, a number key, or a click to commit, or Esc to return to kana composition. The current dictionary matches whole readings for words and listed phrases. Sentence segmentation, okurigana inflection, and Japanese learning are planned.

A `japanese.dict.yaml` beside your config file overrides the default dictionary. Each tab-separated entry contains the word, its hiragana reading, and an optional weight. Updates apply at the next composition. See the [Japanese dictionary sources and licenses](../assets/dictionaries/japanese/README.md).

## Build and run the native smoke test

The macOS frontend uses InputMethodKit for events and marked text. `axrime-egui` renders candidate pages on a background thread, and AppKit displays them in a panel that leaves keyboard focus with the app.

On macOS, install Xcode or Command Line Tools with an Apple SDK, and Node.js 22.12 or later. The build creates `target/AxRime.app` with the settings program and its resources. It uses ad hoc signing by default. Set `AXRIME_CODESIGN_IDENTITY` when you have a signing identity to use.

```sh
sh scripts/build-macos.sh
sh scripts/check-macos.sh
```

The smoke test replays `nihao` through a mock text client and the real AppKit candidate panel. It checks marked text, Space commit, mouse selection, Command-A passthrough, and cancellation when the client changes. It controls secure input state to keep other desktop apps from affecting the replay. Verify input source installation and end-to-end behavior in a logged-in desktop session.

The build compiles the [bundled Pinyin dictionary (Chinese)](../assets/dictionaries/README.md) and includes the English main table and its subtables. Imported Pinyin data and user-provided English or German dictionaries take precedence. To package another set, point `AXRIME_BUNDLED_DICTIONARIES` to a directory containing `pinyin.dict.yaml`, `english.dict.yaml`, its referenced `en_dicts/`, and `Dictionary-NOTICES.txt`. You can also supply `german.dict.yaml` with its source and license. See the [basic German table](../crates/axrime-macos/data/german.dict.yaml).

## Register a development copy

For local debugging, copy the app to your user's input method directory and register it.

```sh
mkdir -p "$HOME/Library/Input Methods"
ditto target/AxRime.app "$HOME/Library/Input Methods/AxRime.app"
"$HOME/Library/Input Methods/AxRime.app/Contents/MacOS/AxRime" --register
```

Use `--register-only` to verify that the system can enumerate the bundle and its input modes. `--register` also queries whether the app and Pinyin mode are enabled. On macOS 15.7.7, a development copy in the user directory was visible to the system but failed to activate in one desktop session with error `-50`. Installing the `.pkg` and adding the source in Keyboard settings worked on the same Mac.
