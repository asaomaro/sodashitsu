# 設計書: 素材を取り込んで利用する（T10.03.materials）

## 1. 素材ストア（`crates/desktop-assistant/src/materials.rs`）
- `crates/desktop-assistant/src/lib.rs` で `#[cfg(all(target_os = "linux", feature = "native-ui"))] pub mod materials;` を公開する。
- 定数:
  - `MAX_MATERIAL_BYTES: usize = 8 * 1024 * 1024`（8 MiB）
  - `MAX_SIDE: u32 = 4096`、`MAX_PIXELS: u32 = 16 * 1024 * 1024`
  - `MAX_MATERIALS: usize = 64`、`MAX_LABEL_CHARS: usize = 64`、`INDEX_SCHEMA: u8 = 1`
- 型と検証:
  - `MaterialFormat`: `Png` / `Jpeg` / `Webp` / `Gif`（マジックバイト判定 + PNG は `png::Decoder` で寸法と IHDR 検証）。
  - `is_valid_material_id(id: &str) -> bool`: 1〜64 文字、ASCII 小文字英数字・`-`・`_` のみ、`..` や区切り禁止。
  - `MaterialMeta { id, label, format, filename, bytes, width, height }` と `MaterialIndex { schema: 1, materials: Vec<MaterialMeta> }`（`#[serde(deny_unknown_fields)]`）。
  - `MaterialStore::default_root()`: `$XDG_DATA_HOME/sodashitsu/materials`（絶対パス時）または `$HOME/.local/share/sodashitsu/materials`。
  - `import(source_path, label)`:
    1. `fs::symlink_metadata(source_path)` で通常ファイルのみ許可（シンボリックリンク・ディレクトリは即拒否）。
    2. 最大 `MAX_MATERIAL_BYTES + 1` バイトだけ読み取り、空または上限超過を拒否。
    3. `detect_and_validate(&bytes)` でマジックバイト＋PNG ヘッダー寸法検証。
    4. 一時ファイル（`0600`）へ書き込み `sync_all`→`rename` で `<id>.<ext>` を配置し、`index.json` も一時ファイル（`0600`）→`sync_all`→`rename` で原子更新（失敗時は一時ファイルを掃除し既存 `index.json` を変更しない）。
  - `list()`, `load(id)`（ID 検証 + ファイル存在・上限・形式再確認して `(MaterialMeta, Vec<u8>)` を返す）, `remove(id)`（対象ファイル削除 + `index.json` 原子更新）。

## 2. 設定関連づけ（`crates/desktop-assistant/src/preferences.rs`）
- `PortraitPreferences` に `#[serde(default, skip_serializing_if = "Option::is_none")] pub custom_material: Option<String>` を追加。
- `Preferences::validate()` で `custom_material` が `Some(id)` の場合は `materials::is_valid_material_id(id)` を検証。既存の `desktop.json`（`custom_material` キーなし）はそのままデコード可能。

## 3. CLI・GTK 素材管理ウィンドウ・立ち絵表示（`src/main.rs`, `src/linux/materials_window.rs`, `src/linux/portrait_window.rs`）
- `src/main.rs`:
  - `USAGE` に `soda-desktop-assistant materials [import <PATH> [--label NAME] | list | use <ID> | clear | remove <ID>]` と `portrait ... [--material ID]` を追記。
  - `materials` サブコマンドを `materials_window::run(flags)` へディスパッチ。
- `src/linux/materials_window.rs`:
  - サブコマンドなし: ログイン不要の GTK 3 ウィンドウ `"素材の取り込み"` を起動し、登録済み素材一覧、`"ファイルを取り込む…"`（`FileChooserDialog`：キャンセル時は 0 変更）、`"立ち絵に設定"`、`"組み込みに戻す"`、`"削除"`、ステータス表示、`"閉じる"`（exit 0）を提供。
  - CLI サブコマンド:
    - `import <PATH> [--label NAME]`: 取り込んで単一行 JSON を stdout へ出力（exit 0）。失敗時は stderr へ理由を出し exit 2。
    - `list`: `{"materials":[...]}` を stdout へ出力（exit 0）。
    - `use <ID>`: `MaterialStore::load(id)` で存在・健全性を検証したうえで `preferences::Store` の `portrait.custom_material = Some(id)` を保存（不在・不正 ID なら `desktop.json` を変更せず exit 2）。
    - `clear`: `portrait.custom_material = None` を保存（exit 0）。
    - `remove <ID>`: ストアから削除し、`desktop.json` の `custom_material` が一致していれば `None` に戻す（exit 0）。
- `src/linux/portrait_window.rs`:
  - `--material <ID>` フラグを追加（`--character` と同時指定は exit 2）。
  - 解決優先順: 明示 `--material <ID>` → 明示 `--character <ID>` → 保存済み `saved.custom_material` → 保存済み `saved.character`。
  - カスタム素材表示時は `MaterialStore::load(id)` のバイト列を `Pixbuf::from_read` で読み込み、`size`（64〜512）へ比率維持スケールして表示し、ウィンドウ名/アクセシブル名に素材ラベルを設定する。保存済み `custom_material` が欠損・破損していた場合は警告を stderr へ出して `saved.character` へフォールバックする（明示 `--material` が欠損している場合は exit 2 で明示エラー）。

## 4. 検証・ドキュメント・台帳
- 単体テスト: `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib materials` および `--lib preferences`。
- リリースビルド: `cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant`。
- 実 GTK E2E スモーク: `scripts/smoke_desktop_materials.py`（隔離 `HOME`/`XDG_*` `0700`、`xvfb-run` + `dbus-run-session` + `GDK_BACKEND=x11` + `NO_AT_BRIDGE=0` で AC2・AC3 をすべて検証）。
- ドキュメント: `docs/desktop-assistant.md` へ素材取り込み・関連づけ・利用・上限を追記。
- 台帳同期: `docs/migration/progress.json`（`T10.03.materials` のみ `accepted`）・`docs/migration/progress.md`・親台帳。
