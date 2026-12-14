# 独立最終レビュー記録: 通知から拡張へ進む（T7.14.notification）

## R1 独立最終レビュー（fresh `research` subagent）
- 結果: `FINDINGS: 1`（MUST 1 件、SHOULD 0 件、NIT 2 件）
- 指摘と対応:
  1. **MUST-1（`scripts/smoke_desktop_extension_notification.py:243-246`）**: 通知窓を `SIGTERM` で終了しており、`"閉じる"` ボタン経由の `window.connect_destroy` → `terminate_ext_children()` → exit `0` が検証されていなかった。
     - 対応: AT-SPI で `"閉じる"` ボタンを操作し `notices_proc.wait(timeout=15) == 0` を厳格検証するよう修正し、実機スモークを再実行して全 PASS を確認。
  2. **NIT-1（`notices.rs` 単体テスト範囲）**: 実機スモークで網羅済みのため非ブロッキングとして受容。
  3. **NIT-2（`smoke_desktop_extension_notification.py:41` 未使用 `WINDOW` import）**: 削除済み。

## R2 独立最終再レビュー（fresh `research` subagent）
- 結果: `FINDINGS: 0`（MUST 0 件、SHOULD 0 件）
- 確認内容: `scripts/smoke_desktop_extension_notification.py` の AT-SPI `"閉じる"` ボタン起動・`rc == 0` 検証（`SIGTERM` 削除）、未使用 `WINDOW` import 削除、および `review.md` 記載の正確性を確認。
