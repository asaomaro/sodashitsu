# レビュー記録

## タスク点検ログ

T1独立Terra R1：source/HTTP/現在WSの差分を正確性・規約で点検。`CHECK: ok` / `FINDINGS: 0`、CLI記録済み。T2のUI結線や通常配布子の実動作は未受入として引き継ぐ。root初稿の一次点検とコンパイル修正を独立件数に混ぜない。


T2独立Terra R1（2件、CLI記録済み）：
- [must][conv:-] `view/tab/file_transfer.rs:902,1067` SSH source/chunk失敗時に開始済みstageへcancelを送らず、途中ファイルと枠がhold期限まで残る。 / 対応: 同じT2で共通cleanupへ修正する。
- [should][conv:-] `view/tab/file_transfer.rs:866` beginのhold_ms固定20000が確認時刻からの残り期限を反映しない。 / 対応: 残り単調期限を使う。

T2 R1の2件を修正し、R2は `CHECK: ok` / `FINDINGS: 0`。取消はsource/chunk失敗と同一WSの画面切替へ適用、hold_msは単調な残期限から取得する。rootの追加点検/実assert失敗はprimary-notes/test-resultに分け、独立件数へ含めない。T3で実通常local/SSH二件と最終sourceEOF後保存replyを必ず確認する。
