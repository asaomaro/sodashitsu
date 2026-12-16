# Test Result: 20261216-20261217-native-tui-extra-input (`T9.02.extra-input`)

## 1. 対象バイナリ・コミット来歴

- **ブランチ**: `feature/native-tui-extra-input`
- **T1 コミット**: `052ff785` (`crates/tui/src/input/extended.rs`, `crates/tui/src/input.rs`)
- **T2 コミット**: `5691abf4` (`scripts/smoke_terminal_ibus_ime.py`, `scripts/smoke_terminal_wayland_input.py`)
- **検証バイナリ (`target/release/soda`)**: SHA-256 `bcc056ba71550d9c0c32399dae8e83c017275909cd5faf6d610a64ebac128be5`

## 2. 検証結果

### 2.1 Rust 単体試験 (AC1)
- コマンド: `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui input::`
- 結果: **43 passed; 0 failed**（既存 XTerm `modifyOtherKeys` / 基本 `CSI u` / 分割読取り / 無効フレーム拒否に加え、Kitty `:1/:2/:3` press/repeat/release フィルタ、shifted/base・associated text・空修飾子、CapsLock/NumLock 除去と `HYPER`/`META_KITTY` 拒否、機能キー `:event_type` 正規化・無修飾 `P..=S` SS3・オーバーレイ `local` ルーティングをすべて通過）

### 2.2 実 IBus/Mozc + GTK VTE スモーク (AC2)
- コマンド: `PYTHONPATH="/home/asaomaro/.local/lib/python3.12/site-packages" PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_terminal_ibus_ime.py target/release/soda`
- 環境: 隔離 `unshare` + `dbus-run-session` + `Xvfb` + 実 `ibus-daemon` + `ibus-mozc`（`mozc-jp`）+ GTK 3 / VTE 2.91 + `target/release/soda tui --input`
- 結果: **PASS (exit 0)**
  - `ok real IBus/Mozc preedit sent no terminal input and Enter committed 日本 once to the same run`
  - `ok IBus/Mozc VTE exit restored exact termios state (stty -g match)`
  - `ok IBus/Mozc smoke passed: same pane stayed live after VTE exit`

### 2.3 実 Wayland (`sway` headless + `foot` + `CSI > 3 u` + `wtype`) スモーク (AC1, AC3)
- コマンド: `PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_terminal_wayland_input.py target/release/soda`
- 環境: 隔離 `/tmp/soda-wayland-tools`（`sway 1.9` headless + `foot 1.16.2` + `wtype 0.4`）上で `printf '\033[>3u'`（Kitty disambiguate + report event types）有効化状態で `target/release/soda tui --input` を起動
- 結果: **PASS (exit 0)**
  - `ok real Wayland Sway + foot (CSI > 3 u) + wtype: ordinary, Ctrl+A (Kitty CSI u), Up arrow (no release dup), and 日本 delivered to real PTY`
  - `ok real Wayland foot exit restored exact termios state (stty -g match)`
  - `ok real Wayland smoke passed: same pane stayed live after foot exit`

### 2.4 `aidev smoke`・台帳整合 (AC4)
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: **PASS (`exit 0, 17 本`)**
- `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-tui-extra-input.json`: **OK（受入重み 63.21/67 = 94.3%、完全受入 51/67 = 76.1%、受入段階 201/225 件）**
