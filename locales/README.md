# Interface translations

The arrays in [messages.json](messages.json) have a fixed order of **Simplified Chinese, English and Japanese**. Use short, idiomatic text that describes the same action and permission scope in every language.

- Use stable lowercase snake case keys. Placeholders are `{0}`, `{1}` and so on. Each appears once per translation. They can move to suit the language. Supply the device name or count as an argument. Never use a translated string as a protocol field.
- Native code uses `tr!(key)` and `tr!(key, value)`. The build script validates translations and emits compiled Rust functions. The browser uses `t('key', value)` with the same JSON. Run the web build before the Rust build after changing text.
- `system` detects the OS language. Chinese and Japanese locale families map to `zh` and `ja`, with English for the remaining locales. An explicit selection applies immediately and is saved separately from keys and layout. Existing third-party errors and system prompts can use their own language.
- Test first launch, both roles, pairing and upgrade prompts, preview consent, the tray, the close dialog and Settings in all three languages. Include 840 × 568 logical pixels, dark appearance and 125% scaling. Ensure the consent text stays accurate when truncated device names are present.

## Fallback typefaces

The native window uses installed fonts first. Two small, offline Noto Sans subsets supply the Chinese and Japanese interface characters on systems without matching fonts. The source fonts were modified for the app by subsetting, instancing at weight 500 and renaming. The [SIL Open Font License](fonts/OFL.txt) applies to the subsets. Custom device names may require a complete system typeface. The browser uses the same local subsets.

The compiled subsets are checked in. Only regenerate them when adding CJK characters or updating the upstream fonts. Fetch these files from [google/fonts at ba5b6e57f9ba](https://github.com/google/fonts/tree/ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9/ofl) and save under the local names below.

| Upstream path | Local input |
| --- | --- |
| `ofl/notosanssc/NotoSansSC[wght].ttf` | `SC.ttf` |
| `ofl/notosansjp/NotoSansJP[wght].ttf` | `JP.ttf` |
| `ofl/notosanssc/OFL.txt` | `SC-OFL.txt` |
| `ofl/notosansjp/OFL.txt` | `JP-OFL.txt` |

Use a disposable Python environment with `fonttools==4.60.2`. The [subset script](../scripts/subset_fonts.py) checks the original file digests before writing to `locales/fonts`.

```sh
python scripts/subset_fonts.py /path/to/inputs
npm run build --prefix web
cargo test --locked bundled_ui_subsets
```
