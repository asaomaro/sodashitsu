# レビュー: native server PTY

## タスク点検ログ
- [must] T1 R1: EOFで即breakするため、期限前の同期更新bufferが最終画面へ反映されない。正常EOFで保留同期更新を確定し、即終了する実子で回帰検証する。根拠: panes/owner.rs EOF branch [conv:regression-negative-control]
- T1 R2: CHECK ok / FINDINGS 0。EOF finish_input/残出力反映と実子回帰・fix-only負対照の修正差分を再点検。R1 mustは解消。
- cross R1: CHECK ok / FINDINGS 0。current API/owners/認証・保存・TLS/実通信smoke・docsの横断整合を点検。

## 最終独立レビュー R1
CHECK: ok
FINDINGS: 0

fresh native_server_pty_finalがad70fcc..6422bf1の全差分を要件/価値/正確性/保守性/規約で点検。rootもAC1–5/source/受入とraw証跡を照合。T1 EOF修正と現在のlease/停止境界を確認し指摘なし。committed外部15smoke/config exact復元済み。親T5のWS継続配信/sequence/描画snapshot/再接続とVueは未完了のまま次へ。
