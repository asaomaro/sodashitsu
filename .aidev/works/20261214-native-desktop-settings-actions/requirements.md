# 要件定義: 音声・外見などのネイティブ設定を使う（T10.01.settings-actions）

## 目的
既存のネイティブ設定（接続先・立ち絵・音声：`20261203-native-desktop-preferences` で実装・検証済み）に加え、未実装の残余項目であったデスクトップ全体のテーマ（`system` / `light` / `dark`）・窓レイヤー（`normal` / `always_on_top`）・トレイ常駐設定（`tray_enabled`）を `desktop.json`（現行 schema 1）へ永続化し、ネイティブ設定窓での編集・保存・再読込みと立ち絵窓への反映を実機で確認して `T10.01.settings-actions` を受入する。

## 受け入れ基準（AC）
- [ ] AC1: 外見・窓レイヤー・トレイ設定の永続化と厳格検証（単体テスト） — `crates/desktop-assistant/src/preferences.rs` へ `AppearancePreferences { theme: DesktopTheme, window_layer: WindowLayer, tray_enabled: bool }` を追加し、既存 `desktop.json`（`appearance` 省略時は既定値）を壊さずに読み書きでき、未知の `theme` / `window_layer` / 未知フィールドは `Error::InvalidDocument` で fail-closed 拒否すること。
- [ ] AC2: ネイティブ設定窓 UI と立ち絵窓への実反映 — `crates/desktop-assistant/src/linux/settings_window.rs`・`settings_window/draft.rs` に AT-SPI 操作可能なコントロール（`デスクトップテーマ`・`窓レイヤー`・`トレイ常駐`）を追加して保存・再読込み・未保存草稿管理を行い、設定窓および立ち絵窓（`crates/desktop-assistant/src/linux/portrait_window.rs`）の双方へ GTK ダークテーマ設定（`gtk-application-prefer-dark-theme`）および `set_keep_above`（常に手前）を反映すること。
- [ ] AC3: 実機 Linux X11 + GTK/AT-SPI スモーク（`scripts/smoke_desktop_settings_actions.py`） — 隔離 `HOME` / `XDG_CONFIG_HOME` の `DISPLAY=:98 dbus-run-session` 上で以下を確認すること:
  1. `soda-desktop-assistant settings` で `デスクトップテーマ` を `ダーク`、`窓レイヤー` を `常に手前`、`トレイ常駐` を ON にして `保存` → `閉じる`（exit `0`）後、`desktop.json`（`0600`）に `appearance: {"theme":"dark","window_layer":"always_on_top","tray_enabled":true}` が保存されていること。
  2. `soda-desktop-assistant settings` を再起動した際に保存値が UI へ復元されること。
  3. `soda-desktop-assistant portrait` を起動した際に保存済み外見設定を適用して正常表示・終了（exit `0`）し、`desktop.json` を書き換えないこと。
  4. 不正な `appearance.theme = "neon"` を持つ `desktop.json` に対して `settings` が fail-closed で読み込みエラーを表示し、元の `desktop.json` を破壊しないこと（負対照）。
- [ ] AC4: ドキュメント・進捗台帳・標準検証 — `docs/desktop-assistant.md` へテーマ・窓レイヤー・トレイ常駐設定の仕様を追記し、`docs/migration/progress.json` の `T10.01.settings-actions`（重み `1/11`）のみを `accepted` に同期し（`T10.01.windows`・`T10.01.macos` は `remaining` 維持）、`migration-progress.py --check --previous`・`aidev smoke`（17/17）・独立最終レビュー（`FINDINGS: 0`）・`aidev verify --strict` を通すこと。

## 非対象
- `T10.01.windows`・`T10.01.macos`、OS ネイティブのシステムトレイアイコン常駐プロセス自体（本 work では設定値 `tray_enabled` の永続化・UI・再読込みまで）、旧 Node.js 設定の初回移行・互換読み取り。
