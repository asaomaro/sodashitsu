# レビュー: native server PTY

## タスク点検ログ
- [must] T1 R1: EOFで即breakするため、期限前の同期更新bufferが最終画面へ反映されない。正常EOFで保留同期更新を確定し、即終了する実子で回帰検証する。根拠: panes/owner.rs EOF branch [conv:regression-negative-control]
- T1 R2: CHECK ok / FINDINGS 0。EOF finish_input/残出力反映と実子回帰・fix-only負対照の修正差分を再点検。R1 mustは解消。
- cross R1: CHECK ok / FINDINGS 0。current API/owners/認証・保存・TLS/実通信smoke・docsの横断整合を点検。
