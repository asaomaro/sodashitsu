# 判断記録: 20261214-native-desktop-materials（T10.03.materials）

- **D1（`desktop.json` schema 1 互換維持）**: `PortraitPreferences` へ `#[serde(default, skip_serializing_if = "Option::is_none")] pub custom_material: Option<String>` を追加し、既存の設定ファイルおよび `settings_window` の草稿（`draft::Values`）が `custom_material` を破壊せず保持する設計とした。
- **D2（マジックバイト＋PNG IHDR 検証と原子的プライベート保存）**: 拡張子任せにせずマジックバイト（PNG/JPEG/WebP/GIF）と `png::Decoder` 寸法検証を行い、`symlink_metadata` でシンボリックリンク・ディレクトリを拒否、`$XDG_DATA_HOME/sodashitsu/materials`（`0700`）へ一時ファイル（`0600`）→`sync_all`→`rename` で原子的に保存する方式とした。
- **D3（欠損時フォールバックと明示指定の区別）**: 保存済み `custom_material` が削除・欠損していた場合は `portrait` が組み込みキャラクターへ安全にフォールバックする一方、明示 `--material <ID>` が不在・不正の場合は終了コード `2` で失敗させる契約とした。
