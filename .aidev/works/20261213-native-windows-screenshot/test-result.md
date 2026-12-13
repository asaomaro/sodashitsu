# 検証結果: Windowsで画面取得する（T10.03.windows-capture）

## 対象・成果物識別
- ブランチ: `feature/native-windows-screenshot`（ベース `main` @ `f9393275`）
- T1 コミット: `3e8fd682`
- Windows MSVC `soda-desktop-screenshot.exe`（PE `MZ`）SHA-256: `adc20ca3a8e04698e9c5f5fe94fc6b7da6d63bae260cd2252e6824d685561e55`

## 1. 書式・単体テスト・ビルド（AC1, AC2）
| 項目 | コマンド | exit | 結果 |
| --- | --- | ---: | --- |
| 書式検査 | `cargo fmt -p sodashitsu-desktop-assistant -- --check` | 0 | PASS |
| Linux 単体テスト | `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib screenshot` | 0 | PASS（6 passed / 0 failed） |
| Windows MSVC ライブラリ単体テスト | `cargo.exe test --release --locked ... -p sodashitsu-desktop-assistant --features native-windows-capture --lib screenshot` | 0 | PASS（6 passed / 0 failed） |
| Windows MSVC バイナリー単体テスト | `cargo.exe test --release --locked ... -p sodashitsu-desktop-assistant --features native-windows-capture --bin soda-desktop-screenshot` | 0 | PASS（1 passed / 0 failed） |
| Windows MSVC リリースビルド | `cargo.exe build --release --locked ... -p sodashitsu-desktop-assistant --features native-windows-capture --bin soda-desktop-screenshot` | 0 | PASS（2.85s） |

## 2. Windows 11 実機 GUI スモーク検証（AC1, AC3）
- コマンド: `python3 scripts/smoke_windows_screenshot.py`
- 終了コード: `0`（`status: "PASS"`）
- 確認内容:
  - **CLI 境界**: `--help` exit `0`（`Usage: soda-desktop-screenshot`）、不正引数 2 件（`--unknown-flag`, `--save-path` 値欠落）exit `2`。
  - **モニター一覧・更新・未取得終了**: Win32 タイトル `"画面取得"`、`GetWindowDisplayAffinity == 0x11 (WDA_EXCLUDEFROMCAPTURE)`、実モニター `\\.\DISPLAY1 (主) 3200x2000 (0,0)` 表示、初期および `"一覧を更新"` とも `"モニター 1 件を表示中（未取得）"`、`WM_CLOSE` exit `0`、出力ファイル未作成。
  - **取得・1 回限定・プレビュー・PNG 保存**: `"取得"` 実行後に `"取得完了: 3200x2000 / PNG 1203739 bytes（回数 1）"`、更新なしの 2 回目 `"取得"` で `"同じ選択からは一度だけ取得できます"`、`"PNGを保存…"` で `"保存完了: 1203739 bytes"`、`WM_CLOSE` exit `0`。保存 PNG の `IHDR` 寸法が実モニター物理寸法 `3200x2000` と一致（`1,203,739 bytes <= 8 MiB`）。
  - **既存ファイル保護**: 既存ファイル指定時に `"既存ファイルがあるため上書きしませんでした"`、`WM_CLOSE` exit `0`、既存ファイル SHA-256（`0f4119b2075d40ed5c00ac7fa6ce8c81f8b6d49073fbda79df0e11de75a351b4`）が完全に不変。

## 3. 標準スモーク・台帳整合・厳格検証（AC4）
- `python3 scripts/migration-progress.py --check --previous <prev>`: exit `0`（`OK: 受入重み 59.58/67 (88.9%）、完全受入 47/67 (70.1%)。段階: 受入済み 173/225 件`、`59.44/67 (88.7%) → 59.58/67 (88.9%)`、`T10.03.windows-capture` のみ追加受入）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: exit `0`（`smoke: pass (exit 0, 17 本)`、4m21s）
- `./scripts/aidev verify --strict`: 独立最終再レビュー（R2 `FINDINGS: 0`）通過後に確認済み（exit `0`）
