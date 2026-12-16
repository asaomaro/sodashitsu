# Independent Final Review: 20261216-20261217-native-tui-extra-input (`T9.02.extra-input`)

- **Reviewer**: Independent fresh-context reviewer (`b30b4006-a564-41f0-95f4-115178cf128d`)
- **Target**: `crates/tui/src/input/{extended.rs,../input.rs}`, `scripts/smoke_terminal_{ibus_ime,wayland_input}.py`, `docs/tui.md`, `docs/migration/{progress.json,progress.md}`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261216-20261217-native-tui-extra-input/*`
- **Binary SHA-256 (`target/release/soda`)**: `bcc056ba71550d9c0c32399dae8e83c017275909cd5faf6d610a64ebac128be5`（一致確認）
- **Verdict**: **PASS (`FINDINGS: 0`)**

## Audit Summary
1. **Implementation (`extended.rs`, `input.rs`)**: `CSI ... : ... A..D/F/H/P..S/~` の `Token::Extended` ルーティング、`known_csi_key` の `:` 許容、Kitty `CSI u` サブパラメータ（`codepoint:shifted:base`・空修飾子・`:1/:2` 受理・`:3` release 破棄・非制御 Unicode 関連テキスト検証）、ロックビット（`CapsLock`/`NumLock`）除去と `Hyper`/`Meta_Kitty` 拒否（D1・既存 `\x1b[97;17u` 契約整合）、機能キーの無修飾 `P..=S` SS3 正規化・オーバーレイ `allows_*` ルーティングすべて適切。エッジケース不具合なし。
2. **Real-Environment Smoke Scripts**:
   - `scripts/smoke_terminal_ibus_ime.py`: 隔離 `unshare` + `dbus-run-session` + `Xvfb` + `ibus-daemon`/`mozc-jp` + GTK VTE で preedit 非漏洩・単一確定・`stty -g` 復元・終了後 PTY 継続を検証。
   - `scripts/smoke_terminal_wayland_input.py`: 隔離 `sway` headless + `foot`（`CSI > 3 u`）+ `wtype` で通常・Kitty `CSI u` Ctrl+A・Up 矢印 release 非重複・日本語 UTF-8・`Ctrl+B q` 終了・`stty -g` 復元・終了後 PTY 継続を検証。
3. **Work Docs & Migration Ledgers**: `requirements.md`〜`test-result.md`、`docs/tui.md`、`docs/migration/progress.json`（既存 `note` 保持、`status: "accepted"`、`progressNote` 追記）、親 `tasks.md` すべて整合。

## Findings
- **Must / Should**: 0 件
- **Nit**: `scripts/smoke_terminal_ibus_ime.py` の `run_in_isolated_dbus()` は未使用ヘルパー（非ブロッキング）。

FINDINGS: 0
