# 要件定義: 素材を取り込んで利用する（T10.03.materials）

## 目的
ネイティブデスクトップアシスタント（`soda-desktop-assistant`）において、利用者が任意の立ち絵画像素材（PNG / JPEG / WebP / GIF）を有界な形式・サイズ検証付きで取り込み、保存済み素材と立ち絵設定を関連づけ、取り込んだ素材を実際の GTK 立ち絵ウィンドウ（`soda-desktop-assistant portrait`）で表示・利用できることを検証し、親台帳 `T10.03.materials` を受け入れる。

## 対象範囲
- **素材ストア (`crates/desktop-assistant/src/materials.rs`)**:
  - 保存先は `$XDG_DATA_HOME/sodashitsu/materials`（未設定・相対パス時は `$HOME/.local/share/sodashitsu/materials`）、ディレクトリ `0700`・ファイル `0600`。
  - マジックバイトおよびヘッダー検証により PNG（`png::Decoder` で寸法 `1..=4096`・総画素 `<= 16,777,216` 検証）・JPEG・WebP・GIF を受理する。
  - 空ファイル、8 MiB 超過、シンボリックリンク、ディレクトリ、不正形式、破損 PNG、パストラバーサル ID を拒否し、エラー時は既存素材および `index.json`（`schema: 1`）を一切変更しない。
  - 原子的書込み（一時ファイル→`sync_all`→`rename`）により取り込み（`import`）・一覧（`list`）・読込み（`load`）・削除（`remove`）を提供する。
- **設定関連づけと立ち絵実利用 (`crates/desktop-assistant/src/preferences.rs`, `src/linux/portrait_window.rs`, `src/main.rs`)**:
  - `PortraitPreferences` に任意の `custom_material: Option<String>`（`#[serde(default, skip_serializing_if = "Option::is_none")]`、既存 `desktop.json` schema 1 と完全互換）を追加し、正規素材 ID 形式のみ受理する。
  - `soda-desktop-assistant materials` サブコマンド群（`import <PATH> [--label NAME]`, `list`, `use <ID>`, `clear`, `remove <ID>`）およびログイン不要の GTK 3 素材管理ウィンドウ（`soda-desktop-assistant materials`：ファイル選択キャンセル時は 0 変更、取り込み・関連づけ・解除・削除・「閉じる」exit 0）を提供する。
  - `soda-desktop-assistant portrait [--material <ID>]` で、明示 `--material` または保存済み `custom_material` がある場合に取り込み済み素材を `size`（64〜512）へスケーリングして実 GTK ウィンドウで表示する。明示 `--character` 指定時は組み込みキャラクターを優先し、`custom_material` 欠損時は組み込みキャラクターへ安全にフォールバックする。
- **検証・ドキュメント・台帳**:
  - Rust 単体テスト（`materials`・`preferences`）および隔離 X11（`xvfb-run` + `dbus-run-session`）実 GTK E2E スモーク `scripts/smoke_desktop_materials.py` を実施する。
  - `docs/desktop-assistant.md` に素材取り込み・関連づけ・利用・上限・エラー境界を追記する。
  - `docs/migration/progress.json` の `T10.03.materials` のみを `accepted` に同期し、`docs/migration/progress.md`・親台帳を更新する。

## 非対象範囲
- Linux Wayland 画面取得（`T10.03.wayland-capture`）、macOS 画面取得（`T10.03.macos-capture`）、録音（`T10.03.audio-recording`）、OS 読み上げ（`T10.03.os-speech`）。
- 立ち絵・会話・通知・設定の Windows / macOS ネイティブ UI（`T10.01.windows`, `T10.01.macos`）。
- 旧 Node 版の初回移行や後方互換処理。

## 受け入れ基準（AC）
- [ ] AC1: **有界な取り込み・形式検証・原子的保存とエラー保護（単体テスト）**: PNG / JPEG / WebP / GIF の正常取り込み、空ファイル・8 MiB 超・非対応形式・破損 PNG・シンボリックリンク・不正 ID の拒否、エラー時の既存 `index.json`・既存素材保全、および `PortraitPreferences::custom_material` の schema 1 互換・不正 ID 拒否を Rust 単体テストで確認すること。
- [ ] AC2: **CLI/GUI の関連づけ・解除・削除・取消境界**: `soda-desktop-assistant materials import / list / use / clear / remove` の正常系（JSON 出力・`0600` 権限・`desktop.json` 反映）と異常系（不正形式・破損 PNG・シンボリックリンク・不在 ID 関連づけ拒否で既存 `index.json` および `desktop.json` の SHA-256 が不変）、および GTK 3 `soda-desktop-assistant materials` ウィンドウの起動・一覧表示・「閉じる」（exit 0、未操作時は 0 変更）を隔離 X11 で確認すること。
- [ ] AC3: **取り込み素材の立ち絵実利用**: 取り込んで関連づけた PNG 素材が、隔離 X11 上の `soda-desktop-assistant portrait`（および明示 `--material <ID>`）でラベル付きの実 GTK 立ち絵ウィンドウとして描画・AT-SPI 観測でき、「閉じる」（exit 0）で正常終了すること。また明示 `--character captain-robot` で組み込み立ち絵へ上書きできること、`materials remove <ID>` 後に立ち絵が組み込みへ安全にフォールバックすることを確認すること。
- [ ] AC4: **ドキュメント・標準スモーク・台帳整合**: `docs/desktop-assistant.md` へ素材取り込み手順と境界を追記し、`cargo fmt -p sodashitsu-desktop-assistant -- --check`、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、`./scripts/aidev verify --strict` が通過すること。
