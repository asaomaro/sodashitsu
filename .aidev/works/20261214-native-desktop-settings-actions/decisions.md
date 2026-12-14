# 判断記録: 音声・外見などのネイティブ設定を使う（T10.01.settings-actions）

- **D1（`draft.rs` のインデックス配置と音声無効化境界の保持）**:
  - 理由: `Draft::edit` は `PROFILE..=MUTED`（`4..=6`）の変更で音声試聴・話者取得を無効化するため、新規フィールド `THEME = 7`・`WINDOW_LAYER = 8`・`TRAY = 9` を `MUTED` の後ろに配置し、外見変更によって音声処理が不要に中断されないようにした。
- **D2（既存 `desktop.json` schema 1 のオプション既定値維持と fail-closed）**:
  - 理由: `Document::appearance` に `#[serde(default)]` を付けつつ `AppearancePreferences` には `#[serde(default, deny_unknown_fields)]` を指定することで、既存設定ファイルの通常読込を保ちながら不正値（`"neon"` 等）や未知フィールドを確実に拒否できる。
- **D3（静的・連動立ち絵窓双方への `apply_appearance` 適用）**:
  - 理由: 設定窓で保存したテーマ・窓レイヤーが次回起動する立ち絵窓へ一貫して反映されるよう、`settings_window::apply_appearance` を `pub(super)` として共有し、`portrait_window.rs` および `live_portrait_window.rs` の双方から適用した。
