# レビューガイド: native認証

旧認証形式の読み込みを削除し、型付きの単一保存形式と256bit乱数の資格情報へ置き換えた。旧source比較テストを除去し、nativeの正負試験へ変更した。

```mermaid
flowchart LR
  input[入力] --> secret[canonical Secret]
  secret --> actor[有界の認証actor]
  actor --> snapshot[native AuthData snapshot]
  snapshot --> storage[AuthStorage]
  actor --> lease[所有された失効通知]
  lease --> transport[RevocationSink]
```

`auth/data.rs`は必須項目・未知項目・重複を検証し、`secret.rs`は43文字のcanonical表現だけ受理する。`worker.rs`は数値時刻・UUID世代・verifierを直接使う。reset/Logoutの通知lease、受理済意図、同じlock内でのsnapshot確保、Receiverの閉鎖fenceは引き続き所有する。

`auth_smoke`は本番auth featureだけを使用する。HTTP/WSや実ファイル保存の実装済みを意味しない。現行smokeをnativeから積み直すため、旧比較入口はプロジェクトの受入対象から外した。domain以降は次workで整理する。
