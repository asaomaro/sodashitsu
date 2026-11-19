# 検証記録 — 操作元の担当起動結果

## 開発中の確認

Rustの型とSDK104件、Node SDK13件、SDKのTypeScript型検査、サーバーの静的検査が通過した。Bの構造・状態の対象4件、実A/Bの起動7件が通過した。

実OpenSSHの開発ビルドで、2種類のSDKが別プロセスとして動き、元の依頼を照会して成功を取得した。CLI不在について、Rust SDKは `engine_unavailable` を取得した。Aの現在の実行先、Bの通知の回数と照会、通常の一覧、子の停止と通常シェルの復元を確認した。

## 失敗の証跡

開発中の最初のサーバーテストでは、テスト専用の応答制御に `Mutex` のパスがなくコンパイルで停止した。型のパスを修正し、実A/Bの起動7件が通過した。

```text
error[E0425]: cannot find type `Mutex` in this scope
  --> crates/server/src/runtime/tasks/operator.rs:93:15
   |
93 |     response: Mutex<Option<PausedResultResponse>>,
   |               ^^^^^ not found in this scope
error[E0433]: cannot find type `Mutex` in this scope
  --> crates/server/src/runtime/tasks/operator.rs:248:23
   |
248 |             response: Mutex::new(Some(PausedResultResponse { committed, release })),
    |                       ^^^^^ use of undeclared type `Mutex`
```
