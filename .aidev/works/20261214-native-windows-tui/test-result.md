# 検証結果: Windowsの端末で通常操作と再接続を行う（T9.02.windows）

## 対象
- ベースコミット: `a1cb3d7a`
- T1 コミット: `65ee9a3d`（`crates/tui/src/bin/soda_tui.rs`, `crates/tui/src/screen.rs`, `crates/tui/Cargo.toml`, `Cargo.lock`）
- T2 コミット: `c2c57954`（`scripts/smoke_windows_tui.py`）
- Windows 11 リリースバイナリー（R1 修正後）: `soda-tui.exe`（PE `MZ`, SHA-256 `12f66144fda54b8908964423c3943cf9d40258d7829b40be1d0e5c550df264c3`）

## 実行コマンドと結果

| 検証項目 | コマンド | 終了コード | 結果 |
| --- | --- | --- | --- |
| フォーマット検査 | `cargo fmt -p sodashitsu-tui -- --check` | 0 | PASS |
| Linux 単体テスト | `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui --bin soda-tui` | 0 | PASS（2 passed, 0 failed） |
| Windows MSVC 単体テスト | `cargo.exe test --release --locked --manifest-path '\\wsl.localhost\Ubuntu\workspaces\sodashitsu-rust\Cargo.toml' --target-dir "${win_temp}\soda-win-target" -p sodashitsu-tui --bin soda-tui` | 0 | PASS（2 passed, 0 failed） |
| Windows MSVC リリースビルド | `cargo.exe build --release --locked --manifest-path '\\wsl.localhost\Ubuntu\workspaces\sodashitsu-rust\Cargo.toml' --target-dir "${win_temp}\soda-win-target" -p sodashitsu-tui --bin soda-tui` | 0 | PASS（`soda-tui.exe` 生成） |
| Windows 11 実機 TUI スモーク | `python3 scripts/smoke_windows_tui.py` | 0 | PASS（CLI/認証境界 0/2/3、UTF-8 日本語 `WIN_TUI_日本語確認`、強制 TCP 切断→`Reconnecting`→自動再接続後 `WIN_TUI_RECONN:alive_tui`、`Ctrl+B q` exit 0・同一 `run_id` 維持） |
| 進捗台帳整合チェック | `python3 scripts/migration-progress.py --check --previous <prev_from_a1cb3d7a>` | 0 | PASS（`T9.02.windows` のみ増分） |
| 標準結合スモーク | `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` | 0 | PASS（17/17） |

## 進捗台帳への影響
- `T9.02.windows`（重み `1/12`）のみ `remaining` → `accepted`。
- 既存の `T9.03.windows`・`T9.04.windows`・`T9.02.macos` は `remaining` を維持。
