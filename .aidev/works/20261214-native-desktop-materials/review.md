# レビュー結果: 素材を取り込んで利用する（T10.03.materials）

## Round 1（独立最終レビュー `420d8f3f-58af-4530-9660-2987fbbad9f7`）
- 判定: **CHANGES_REQUESTED**（MUST: 0 / SHOULD: 2 / NIT: 3）
  1. [SHOULD] `crates/desktop-assistant/src/preferences.rs` に `PortraitPreferences::custom_material` の不正 ID 拒否（`"../escape"`, `"UPPER"`, `""`）および正常 round-trip の単体テストが不足。
  2. [SHOULD] `portrait --live --material <ID>` が `Options::parse` で受理され `--material` が黙って無視されていた。
- 対応: `preferences.rs` へ不正 ID 拒否・正常 round-trip テストを追加、`portrait_window.rs` で `live && material.is_some()` を `Err(USAGE)`（exit 2）で拒否し `custom_portrait_pixbuf` を `i64` 演算＋クランプ化、`portrait_options_accept_order_and_reject_invalid_combinations` へ `--material` 系の検証を追加。単体テスト（`preferences` 7/7・`bin` 14/14）・リリース再ビルド・隔離 X11 GTK E2E スモーク（`binarySha256: 58444237...`）を再通過。

## Round 2（独立修正再レビュー `46e2876d-5d8b-45a0-ab69-24fb4291200e`）
- 判定: **APPROVED**
- 指摘件数: **FINDINGS: 0**（MUST: 0 / SHOULD: 0 / NIT: 0）
- 確認内容: R1 の全 SHOULD および NIT-2/NIT-3 が解消され、新規問題なし。
