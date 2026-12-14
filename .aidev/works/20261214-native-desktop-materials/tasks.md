# タスク計画: 素材を取り込んで利用する（T10.03.materials）

## タスク
- [x] T1: 素材ストア・設定関連づけ・GTK 素材管理/立ち絵実利用の実装と単体テスト
      AC: AC1, AC2, AC3
      対象: `crates/desktop-assistant/src/lib.rs`, `crates/desktop-assistant/src/materials.rs`, `crates/desktop-assistant/src/preferences.rs`, `crates/desktop-assistant/src/main.rs`, `crates/desktop-assistant/src/linux/materials_window.rs`, `crates/desktop-assistant/src/linux/portrait_window.rs`
      検証: `cargo fmt -p sodashitsu-desktop-assistant -- --check`、`cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib materials`、`--lib preferences`、および `cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` を通す。
- [x] T2: 隔離 X11 実 GTK E2E スモーク作成と実行
      AC: AC2, AC3
      対象: `scripts/smoke_desktop_materials.py`
      検証: 隔離 X11（`xvfb-run` + `dbus-run-session` + `GDK_BACKEND=x11` + `NO_AT_BRIDGE=0`）上で `soda-desktop-assistant materials`（正常取り込み・`0600` 権限・不正形式/破損 PNG/シンボリックリンク/不在 ID 関連づけ拒否と既存状態 SHA-256 不変・GTK 窓起動＆閉じる）および `soda-desktop-assistant portrait`（関連づけ素材表示・`--material` 表示・`--character` 上書き・削除後フォールバック）を確認する。
- [x] T3: ドキュメント更新・標準スモーク・台帳同期・独立最終レビュー・マージ
      AC: AC4
      対象: `docs/desktop-assistant.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-desktop-materials/{decisions,test-result,review}.md`
      検証: `docs/desktop-assistant.md` 追記、`T10.03.materials` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/desktop-assistant/src/{lib,materials,preferences,main}.rs`・`src/linux/{materials_window,portrait_window}.rs` | 素材取り込み・形式/サイズ境界・既存 `desktop.json` 互換・立ち絵表示 | `cargo fmt -p sodashitsu-desktop-assistant -- --check`、`cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib materials`、`--lib preferences`、`cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` |
| `scripts/smoke_desktop_materials.py` | 隔離 X11 での素材管理窓・CLI・エラー保護・立ち絵実描画 | `python3 scripts/smoke_desktop_materials.py` |
| `docs/desktop-assistant.md`・`docs/migration/progress.{json,md}`・親台帳 | 素材取り込み仕様・進捗集計・標準スモーク整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、`./scripts/aidev verify --strict` |
