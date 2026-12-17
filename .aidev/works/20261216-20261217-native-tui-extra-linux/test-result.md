# Test Result: 20261216-20261217-native-tui-extra-linux (`T9.03.extra-linux`)

## 1. 対象バイナリ・コミット来歴

- **ブランチ**: `feature/native-tui-extra-linux`
- **T1 コミット**: `1d148fe5` (`crates/tui/src/clipboard.rs`, `crates/tui/src/view/tab.rs`)
- **T2 コミット**: `d2bd0212` (`scripts/smoke_terminal_extra_linux.py`)
- **検証バイナリ (`target/release/soda`)**: SHA-256 `8d238ab7e50a87cfaa13c44e26fae4d4f229ab5a4123d4093b2cbb9bafa8cad6`

## 2. 検証結果

### 2.1 Rust 単体試験 (AC1)
- コマンド: `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui clipboard::`
- 結果: **PASS**（既存 `clipboard::` 試験に加え、新設の `write_text_rejects_empty_and_over_limit_bytes` および `write_via_command_delivers_utf8_and_reaps_timed_out_helper` を含む全件 PASS）

### 2.2 実環境スモーク (`scripts/smoke_terminal_extra_linux.py`) (AC2, AC3)
- コマンド: `PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_terminal_extra_linux.py target/release/soda`
- **Part B（実 Wayland Sway 1.9 headless + `foot 1.16.2` + `selection-target=none` + `wl-copy`/`wl-paste` + `wtype`）**: **PASS (exit 0)**
  - `ok Part B1 (Wayland foot selection-target=none): scrollback copy stored exact token via wl-copy`
  - `ok Part B2 (Wayland foot): Ctrl+V saved real Wayland PNG and pasted quoted path to PTY`
  - `ok Part B3 (Wayland foot): Sixel text-fallback preserved PTY input and exact stty -g on exit`
- **Part A（隔離 `unshare` + `Xvfb` + 実 GTK 3 / VTE 2.91 + `xclip`）**: **PASS (exit 0)**
  - `ok Part A1 (GTK VTE X11): scrollback copy stored exact token via xclip OS helper`
  - `ok Part A2 (GTK VTE X11): normal PTY input resumed and exit restored exact stty -g`

### 2.3 `aidev smoke`・台帳整合 (AC4)
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: **PASS (`exit 0, 17 本`)**
- `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-tui-extra-linux.json`: **OK（受入重み 63.44/67 = 94.7%、完全受入 51/67 = 76.1%、受入段階 203/225 件）**
