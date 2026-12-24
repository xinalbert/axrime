# AxRime

English · [简体中文](README.zh-CN.md)

<img src="assets/icons/axrime.png" alt="AxRime icon" width="112" height="112">

AxRime is a Rime-style input method engine written in Rust. It supports table-based input, full Pinyin, double Pinyin, and Zhuyin. Pinyin supports selecting phrases in segments and composing full sentences, using `librime` commit `6ad1df9b` as a design reference.

## Installation and help

- **macOS** uses a `.pkg` installer for Pinyin, German, Korean, and Japanese input sources. See [installation and upgrades](docs/macos.en.md#installation-and-upgrades) and [uninstalling and keeping your data](docs/macos.en.md#uninstalling-and-keeping-your-data).
- [Linux guide (Chinese)](docs/linux.md) covers IBus on GNOME and Fcitx 5 Wayland and Qt integration on KDE Plasma.
- [Windows guide (Chinese)](docs/windows.md) covers TSF integration for keystrokes, composition, and committed text in desktop apps.
- Open Settings from the input method menu to switch layouts, import dictionaries, or manage personal entries and learned frequencies. See the [Settings guide (Chinese)](docs/settings.md).

## Command-line tool

The macOS `.pkg` provides the input method and its settings page. The `axrime` terminal command is a separate CLI. You can run the examples below with `cargo run` from the repository root. To use `axrime` directly, install the CLI into Cargo's `bin` directory (`~/.cargo/bin` by default) and make sure that directory is on your `PATH`.

```sh
cargo install --path crates/axrime-cli --locked
axrime --help
```

Use `cargo uninstall axrime-cli` to remove the Cargo-installed CLI.

## Try table-based input

```sh
printf 'a <PageDown> 1\n' | cargo run -q -p axrime-cli -- --page-size 2 \
  crates/axrime-core/tests/fixtures/mini_table.dict.yaml
```

Typing `a` shows `甲` and `乙` on the first page. `<PageDown>` reveals the completion `丙`. Press `1` to print `commit=丙` and clear the composition. For interactive input, use `cargo run -p axrime-cli -- DICTIONARY` and press Return to send each line. Use `<Up>` and `<Down>` to move the highlight and `<Space>` to commit the highlighted candidate or the raw code if the list is empty. `<Enter>` commits the confirmed text and remaining raw code. `<Backspace>` removes the last letter and `<Esc>` clears the code. The default page size is 5 and can be set to any value from 1 to 9.

Dictionaries use UTF-8. The YAML header includes `name` and `version` and ends with `...` on its own line. Each entry is tab-separated. The default column order is `text`, `code`, `weight`, and `columns` can override it. Codes use `a–z` and missing weights default to zero. Entries are sorted by descending weight, with ties resolved in file order. `sort: original` uses file order directly. Both modes put exact matches before completions. Table dictionaries with imported tables, preset vocabulary, or automatic code generation are rejected at load time.

## Try full Pinyin

```sh
printf '%s\n' 'xian 2' "xi'an 1" 'nihao 2 1' | cargo run -q -p axrime-cli -- --pinyin \
  crates/axrime-core/tests/fixtures/mini_pinyin.dict.yaml
```

- Full matches for `xian` include `先 [xian]` and `西安 [xi an]`. For `xi'an`, the full match is `西安 [xi an]`. Both inputs allow selecting the first segment `西` on its own.
- The top candidate for `nihao` combines `你` and `好` from the dictionary. Press `2` to confirm `你`, leaving `你hao` in the composition. Press `1` to select `好`, print `commit=你好`, and clear the composition.

The `code` column in a Pinyin dictionary contains lowercase syllables separated by a single space. Full matches appear before partial matches. When there is no full entry, the engine uses dictionary weights to find a sentence candidate spanning the input. Partial candidates are ordered by their coverage and the dictionary's sort settings. After selecting a partial match, `<Backspace>` edits the remaining code. Once the remaining code is empty, one more `<Backspace>` reopens the last confirmed segment.

If regular and corrected Pinyin produce no full match, AxRime tries initials, mixed full syllables and initials, and completion of the final syllable. Space can still select the top prefix. If there is no full or regular prefix match, the candidate window offers the raw input, followed by matching prefixes from initials when available. Return commits the raw code.

### Compile a Pinyin dictionary

When you import a Pinyin `.dict.yaml` in macOS Settings, AxRime compiles it to `.axdict`. From the repository root, you can use the CLI to compile the sample dictionary, load it, and export the original YAML.

```sh
cargo run --locked -q -p axrime-cli -- dictionary compile \
  crates/axrime-core/tests/fixtures/mini_pinyin.dict.yaml pinyin.axdict
printf 'nihao 1\n' | cargo run --locked -q -p axrime-cli -- pinyin.axdict
cargo run --locked -q -p axrime-cli -- dictionary export pinyin.axdict > pinyin-export.dict.yaml
```

Desktop installations include built-in Chinese and English dictionaries. With full Pinyin, try `nihao`, `playwright`, or `macmin`. Editable tables, upstream versions, and licenses are listed in the [dictionary README (Chinese)](assets/dictionaries/README.md).

### Chinese punctuation

In full Pinyin, typing `nihao,` commits `你好，`. Key mappings, quotation marks, and references are in the [Chinese punctuation guide](docs/punctuation.md).

### Dates, times, and symbols

| Code | Example candidates |
| --- | --- |
| `rq` | 2026-12-22, 2026/12/22, 2026.12.22, 20261222, 2026年12月22日, 2026年12月22日 星期二 |
| `sj` | 09:05:08, 09:05, 9时5分8秒 |
| `rqsj`, `dt` | 2026-12-22 09:05:08, 2026年12月22日 9时5分8秒 |
| `xq` | 星期二, 周二 |
| `nl` | Lunar date for today, for example 农历丙午年正月初一 |
| `ts` | Unix timestamp in seconds |
| `alpha`, `beta`, `gamma`, `pi`, `omega` | α/Α, β/Β, γ/Γ, π/Π, ω/Ω. All 24 Greek letters are available in both cases. |
| `sheshidu`, `celsius` | ℃, °C |
| `huashidu`, `fahrenheit` | ℉, °F |
| `degree` | ° |
| `chenghao`, `chuhao`, `zhengfu`, `budengyu`, `xiaoyudengyu`, `dayudengyu` | ×, ÷, ±, ≠, ≤, ≥ |
| `pingfanggen`, `wuxian`, `baifenbi`, `qianfenbi` | √, ∞, %, ‰ |

Enter a shortcut code as a fresh composition. Dates and times use the local time zone. Press a number key to select a candidate, Space to commit the highlighted item, or Return to commit the raw code. When a symbol shares its code with a full dictionary match, the symbol follows the top dictionary candidate.

Type `vhelp` and select a category to open its candidate page, or type the category code directly. Use `-`, `=`, Page Up, or Page Down to switch pages.

| Code | Category and examples |
| --- | --- |
| `vsx` | Math symbols ±, ≈, ∑, ∫ |
| `vdw` | Units ℃, °C, ㎡, μm |
| `vjt` | Arrows ←, →, ↔, ⇒ |
| `vhb` | Currencies ￥, $, €, £ |
| `vxl`, `vxld` | Lowercase Greek α, β, γ and uppercase Greek Α, Β, Γ |
| `vszq` | Circled digits ①, ②, ③ |
| `vfh` | Common symbols ✓, ★, ©, ™ |

### Currency amounts, calculations, and Unicode

| Input | Candidate |
| --- | --- |
| `v123.45` | 壹佰贰拾叁元肆角伍分 |
| `v=0.1+0.2` | 0.3 |
| `v=(2+3)*4` | 20 |
| `u+03B2`, `u+1F600` | β, 😀 |

Start from an empty composition in full Pinyin. Currency amounts support negatives and two decimal places. The calculator supports `+`, `-`, `*`, `/`, `%` (remainder), and parentheses. Unicode codes accept one to six hexadecimal digits, with letters in either case.

Number keys extend the code. Press Space or click the candidate to commit it. Return commits the raw code and Esc cancels. If an invalid expression produces no candidate, Space commits the raw code.

### Emoji keywords

In full Pinyin, emoji follow matching words among full candidates on the first page. Try `kaixin` or `kx` for `开心` followed by 😄 and 😊, `huli` for `狐狸` followed by 🦊, and `huoguo` for `火锅` followed by 🥘 and 🍲. AxRime inserts up to two emoji at a time. Press the candidate number or click to commit. See the [emoji table and its sources (Chinese)](assets/dictionaries/README.md#emoji-词表).

## Try Xiaohe Double Pinyin

```sh
printf '%s\n' 'nihc 2 1' "xi'an 1" 'uiji <PageDown> 1' 'nihc <Enter>' |
  cargo run -q -p axrime-cli -- --flypy --page-size 2 \
    benchmarks/fixtures/pinyin-smoke-v1.dict.yaml
```

These four sequences commit `你好`, `西安`, `时机`, and the raw code `nihc`. Use `--flypy` with your existing full Pinyin `.dict.yaml`. The composition shows actual keystrokes and candidates display canonical Pinyin. Xiaohe supports final-key completion, apostrophe separators, and reopening a segment with Backspace. Date and symbol shortcuts and mixed Chinese and English input are available in full Pinyin. On desktop, pick the spelling layout from [Settings (Chinese)](docs/settings.md#拼写方案).

## Load spelling rules from a Rime schema

Pass a `double_pinyin_flypy.schema.yaml` file and a dictionary with full Pinyin codes. This example commits `你好` for `nihc`.

```sh
printf 'nihc <Space>\n' | cargo run -q --locked -p axrime-cli -- \
  --speller-algebra /path/to/double_pinyin_flypy.schema.yaml \
  benchmarks/fixtures/pinyin-smoke-v1.dict.yaml
```

The CLI reads `speller.algebra` from the `.schema.yaml` file and applies `erase`, `derive`, `xform`, `xlit`, `abbrev`, and `fuzz` in order. `derive` supports the `abbrev`, `fuzz`, and `correction` tags. Candidates display the dictionary's canonical Pinyin and the composition shows actual keystrokes. Patterns use Rust regular expression syntax, and replacements can reference numbered captures such as `$1`. Schema references, patches, and desktop schema import are planned. Choose one of `--speller-algebra`, `--pinyin`, and `--flypy`.

## Try context-aware ranking

```sh
printf 'shiji 1\n' | cargo run -q -p axrime-cli -- --pinyin \
  --bigram benchmarks/fixtures/pinyin-context-v1.bigram.tsv \
  --previous-word 实验 benchmarks/fixtures/pinyin-smoke-v1.dict.yaml
```

With `实验` as the previous word, the CLI prints `commit=试剂`. With `历史`, it prints `commit=世纪`. If you omit `--previous-word`, the top candidate for `shiji` is `实际`. The flag takes one already segmented word from the caller. See the [benchmark guide (Chinese)](docs/benchmark.md) for commands and results.

```sh
printf 'shijibianhua 1\n' | cargo run -q -p axrime-cli -- --pinyin \
  --bigram benchmarks/fixtures/pinyin-sentence-v1.bigram.tsv \
  --previous-word 历史 benchmarks/fixtures/pinyin-sentence-v1.dict.yaml
```

This prints `commit=世纪变花`. When you omit `--previous-word`, transitions between words still affect sentence search and the top candidate becomes `试剂变化`.

## Development

AxRime supports Rust 1.88 and later. Install the `rustfmt` and `clippy` toolchain components, then run this command from the repository root.

```sh
sh scripts/check.sh
```

See the [native macOS smoke test](docs/macos.en.md#build-and-run-the-native-smoke-test). AxRime renders its own candidate windows with `axrime-egui`, Fluent pagination labels, and [local font fallback (Chinese)](docs/fonts.md).

## Settings

The settings page uses Vue, TypeScript, and Fluent. Open it in your default browser from the input method menu. **Done** stops the settings server, which also exits after roughly 10 minutes of inactivity. You can change the candidate page size with the CLI or YAML as well. The native input method reads the saved value at the next composition. See the [Settings guide (Chinese)](docs/settings.md) for platform menus, build instructions, and examples.

The following contributor references are in Chinese.

- [Architecture and workspace layout](docs/architecture.md)
- [Roadmap and acceptance criteria](docs/roadmap.md)
- [Benchmarks and replay commands](docs/benchmark.md)
- [librime source and sample index](docs/librime-reference.md)
- [Project constraints and skills](AGENTS.md)
- [Implementation notes](docs/lessons/README.md)

## License

AxRime uses the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE). Third-party dependencies and materials retain their own licenses. The bundled [Chinese and English dictionaries](assets/dictionaries/README.md) follow the upstream licenses recorded there.
