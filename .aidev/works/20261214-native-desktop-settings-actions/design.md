# 設計書: 音声・外見などのネイティブ設定を使う（T10.01.settings-actions）

## 1. 設定ストア拡張（`crates/desktop-assistant/src/preferences.rs`）
- `DesktopTheme`（`System` / `Light` / `Dark`、`#[serde(rename_all = "snake_case")]`、既定 `System`）および `WindowLayer`（`Normal` / `AlwaysOnTop`、`#[serde(rename_all = "snake_case")]`、既定 `Normal`）を定義。
- `AppearancePreferences { pub theme: DesktopTheme, pub window_layer: WindowLayer, pub tray_enabled: bool }`（`#[serde(default, deny_unknown_fields)]`、既定 `System` / `Normal` / `false`）を `Preferences` および `Document`（`#[serde(default)]`）へ追加。
- `Preferences::eq` に `self.appearance == other.appearance` を含め、未保存変更検出・CAS 競合検出へ統合する。
- 単体テストで既定値・round-trip・`appearance` 省略時の既存 schema 1 読込・不正値（`"neon"` 等）の `Error::InvalidDocument` 拒否を検証する。

## 2. 設定窓 UI・草稿管理と立ち絵窓への反映
- **`crates/desktop-assistant/src/linux/settings_window/draft.rs`**:
  - `COUNT = 10` とし、`MUTED = 6` の後ろへ `THEME = 7`・`WINDOW_LAYER = 8`・`TRAY = 9` を追加して `NAMES` を更新する（`PROFILE..=MUTED` の音声無効化範囲を維持し、外見変更で音声状態を無効化しない）。
  - `pub struct Values` へ `pub theme: DesktopTheme`, `pub window_layer: WindowLayer`, `pub tray_enabled: bool` を追加し、`Values::from_preferences`・`Values::validated`・`Values::same`・`Values::copy_field`・`Values::describe`（および `Draft::edit` / `dirty` / `dirty_against` / `saved` / `loaded`）で完全管理する。
- **`crates/desktop-assistant/src/linux/settings_window.rs`**:
  - 新規セクション「外見と窓」に以下 3 コントロールを追加（AT-SPI 名を設定）:
    - `デスクトップテーマ`（`gtk::ComboBoxText`: `"システム"` / `"ライト"` / `"ダーク"`、`accessible.set_name("デスクトップテーマ")`）
    - `窓レイヤー`（`gtk::ComboBoxText`: `"通常"` / `"常に手前"`、`accessible.set_name("窓レイヤー")`）
    - `トレイ常駐`（`gtk::CheckButton::with_label("トレイに常駐する")` へ明示的に `accessible.set_name("トレイ常駐")` を設定）
  - 共通ヘルパー `pub(super) fn apply_appearance(window: &gtk::Window, appearance: &AppearancePreferences)` を提供し:
    - `if let Some(settings) = gtk::Settings::default()` に対して `DesktopTheme::Dark` → `set_gtk_application_prefer_dark_theme(true)`、`DesktopTheme::Light` / `System` → `false`
    - `WindowLayer::AlwaysOnTop` → `window.set_keep_above(true)`、`Normal` → `false`
  - 設定窓の初期表示・再読込み・保存完了時に `apply_appearance` を適用する。
- **`crates/desktop-assistant/src/linux/portrait_window.rs`・`crates/desktop-assistant/src/linux/live_portrait_window.rs`**:
  - 静的立ち絵窓（`portrait_window.rs`）の構築時に `saved.appearance` を読み、`super::settings_window::apply_appearance(&window, &saved.appearance)` を適用する。
  - 連動立ち絵窓（`live_portrait_window.rs`）へ `saved.appearance` を渡し、固定の `set_keep_above(true)` を `apply_appearance`（`AlwaysOnTop` なら `true`、`Normal` なら `false`、およびテーマ適用）へ置き換える。

## 3. 実機スモーク（`scripts/smoke_desktop_settings_actions.py`）
- 隔離 `HOME` / `XDG_CONFIG_HOME` + `DISPLAY=:98 dbus-run-session` 上で `target/release/soda-desktop-assistant` を起動:
  1. `settings` 窓で AT-SPI 経由により `デスクトップテーマ` を `ダーク`、`窓レイヤー` を `常に手前`、`トレイ常駐` を ON にして `保存` → `閉じる`（exit `0`）。
  2. `desktop.json`（mode `0600`）の `appearance` が `{"theme":"dark","window_layer":"always_on_top","tray_enabled":true}` であることを検証。
  3. `settings` 窓を再起動し、`トレイ常駐` が checked 状態かつ `デスクトップテーマ`・`窓レイヤー` が復元されていることを確認して `閉じる`（exit `0`）。
  4. `portrait` 窓を起動し、`操舵室の立ち絵` が正常描画されて `閉じる`（exit `0`）し、`desktop.json` が不変であることを確認。
  5. `desktop.json` の `appearance.theme` を `"neon"` へ書き換えた負対照で `settings` 窓を起動し、読込エラーが表示されて `desktop.json` が上書きされないことを確認。

## 4. ドキュメント・台帳
- `docs/desktop-assistant.md` へテーマ・窓レイヤー・トレイ常駐設定の仕様と非対象範囲を追記。
- `docs/migration/progress.json` の `T10.01.settings-actions`（重み `1/11`）のみを `accepted` へ同期し、`docs/migration/progress.md`・親台帳を更新。
