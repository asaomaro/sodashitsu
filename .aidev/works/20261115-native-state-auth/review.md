# レビュー記録

## タスク点検ログ
- [must][conv:-] crates/server/src/auth/data.rs:29 隣接tagのunit variantがuninitializedのrecord:nullを許容 / 対応: T1 R1、内部tag＋空struct variantで項目存在を拒否。両key順の回帰試験、修正箇所のみ戻した再buildで失敗101、exact byte復旧後成功0（null-record-proof.jsonとraw負対照/正対照）。

T1 R2: CHECK: ok / FINDINGS: 0。
