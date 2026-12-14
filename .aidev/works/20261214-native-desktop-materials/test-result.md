# 検証結果: 素材を取り込んで利用する（T10.03.materials）

## 対象・成果物識別
- ブランチ: `feature/native-desktop-materials`（ベース `main` @ `ddb7e735`）
- T1 コミット: `8014a747` / T2 コミット: `642d6f19`
- リリースバイナリー `target/release/soda-desktop-assistant` SHA-256: `5844423700b59a2feb976ee3317d50dc29eea75ea2fdba9fb7c3b2c1d6eb70a9`

## 1. 書式・単体テスト・ビルド（AC1）
| 項目 | コマンド | exit | 結果 |
| --- | --- | ---: | --- |
| 書式検査 | `cargo fmt -p sodashitsu-desktop-assistant -- --check` | 0 | PASS |
| 素材ストア単体テスト | `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib materials` | 0 | PASS（1 passed / 0 failed） |
| 設定単体テスト | `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib preferences` | 0 | PASS（7 passed / 0 failed） |
| バイナリー単体テスト | `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` | 0 | PASS（14 passed / 0 failed） |
| リリースビルド | `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` | 0 | PASS |

## 2. 隔離 X11 実 GTK 3 + AT-SPI E2E スモーク（AC2, AC3）
- コマンド: `DISPLAY=:98 dbus-run-session -- /usr/bin/python3 scripts/smoke_desktop_materials.py`
- 終了コード: `0`（`status: "PASS"`）
- 確認内容:
  - 有効 PNG（`120x160`）の取り込み・一覧・`0700`/`0600` 権限・`materials use <id>` による `desktop.json` 関連づけを確認。
  - 不正形式（偽 PNG）・破損 PNG・シンボリックリンク・不在 ID / `../escape` 関連づけをすべて exit `2` で拒否し、既存 `index.json` および `desktop.json` の SHA-256 が完全に不変であることを確認。
  - GTK 3 `"素材の取り込み"` ウィンドウの起動・ボタン観測・`"閉じる"`（exit `0`、状態不変）を確認。
  - GTK 3 `"操舵室の立ち絵"` ウィンドウで保存済み `custom_material` および明示 `--material <id>` の表示（AT-SPI `"青いカスタム立ち絵"`）・`"閉じる"` exit `0`、`--character captain-robot` による組み込み上書き（`"ロボット船長"`）、および `materials remove <id>` 後の `--material` exit `2` 拒否と通常起動時の組み込みフォールバック（`"女性船長"`）を確認。

## 3. 標準スモーク・台帳整合・厳格検証（AC4）
- `python3 scripts/migration-progress.py --check --previous <prev>`: exit `0`（`OK: 受入重み 60.02/67 (89.6%）、完全受入 47/67 (70.1%)。段階: 受入済み 176/225 件`、`59.87/67 (89.4%) → 60.02/67 (89.6%)`、`T10.03.materials` のみ追加受入）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: exit `0`（`smoke: pass (exit 0, 17 本)`、4m34s）
- `./scripts/aidev verify --strict`: 独立最終再レビュー（R2 `FINDINGS: 0`）通過後に確認済み（exit `0`）
