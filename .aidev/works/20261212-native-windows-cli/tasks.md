# タスク分解: Windows ネイティブ配布 CLI（`sodactl.exe`）の実機起動・認証・終了の正式受入（T9.01.windows）

## タスク
- [x] T1: `crates/sodactl/Cargo.toml` の最小修正、Windows MSVC リリースビルド（正例）および Linux 側 `sodactl` 単体試験確認
      AC: AC1
      検証: `crates/sodactl/Cargo.toml` の `sodashitsu-extension-host` 依存へ `features = ["registration"]` を追加（`Cargo.lock` 無変更）し、Windows 11 ホストで `cargo build --release --locked -p sodactl --bin sodactl` が成功して `sodactl.exe` を生成すること、および Linux 側で `cargo test --release --locked -p sodactl` が全通過することを確認する（修正前 `E0433` 負対照と対比して `test-result.md` へ記録）。
- [x] T2: `scripts/package-windows-cli.py` および `scripts/smoke_windows_cli.py` の実装と Windows 11 実機実行確認
      AC: AC2
      検証: `scripts/package-windows-cli.py` で `sodashitsu-windows-x86_64-cli-<commit12>.zip` を生成し、`scripts/smoke_windows_cli.py` で Windows 一時ディレクトリ展開・`manifest.json` SHA-256/サイズ・PE `MZ` 検証および展開済み `sodactl.exe` の `--help`（exit 0）・入力エラー（exit 2: `SODA_SESSION` 未設定・非ループバック HTTP URL）・未認証（exit 3: 不正 43 文字 `SODA_SESSION`）・`login`/`session`/`state`/`logout`（exit 0・JSON 契約）・ログアウト後 `session`（exit 3 失効）をすべて確認する。
- [x] T3: `docs/sodactl.md` への Windows x86_64 MSVC 配布 `sodactl.exe` 提供範囲および除外境界の追記
      AC: AC3
      検証: `docs/sodactl.md` に Windows 配布 `.zip` 構成・起動/認証/終了・終了コード（0/2/3）および除外境界を追記する。
- [x] T4: 標準スモーク（17/17 本）による退行確認
      AC: AC4
      検証: `./scripts/aidev smoke` を実行し 17/17 本全通過を確認する。
- [x] T5: 進捗台帳・親台帳同期、証跡記録、独立レビューおよび着地（ローカルコミット・push・`main` マージ＆push）
      AC: AC5
      検証: `docs/migration/progress.json`（`T9.01.windows` のみ `accepted`、`baseline`/`title`/`note`/`weight`・残余 `T9.01.macos`・`T9.02.windows`〜`T9.04.windows`・`T11.01.windows`〜`T11.03.windows` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させた上で、`decisions.md`・`test-result.md` を記録し、独立 cross レビュー・fresh final レビュー通過後に着地する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/sodactl/Cargo.toml` | Windows MSVC `sodactl.exe` ビルドおよび Linux `sodactl` ビルド・単体試験 | Windows `cargo build --release --locked -p sodactl --bin sodactl`、Linux `cargo test --release --locked -p sodactl` |
| `scripts/package-windows-cli.py`・`scripts/smoke_windows_cli.py` | Windows CLI 配布 `.zip` 生成・展開・`sodactl.exe` 起動/認証/終了・契約 | `python3 scripts/smoke_windows_cli.py` |
| `docs/sodactl.md`・`docs/migration/progress.{json,md}`・親台帳 | Windows CLI 提供範囲仕様・進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`./scripts/aidev smoke` |
