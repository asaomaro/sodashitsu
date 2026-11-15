# Rust版の認証部品

`server` crateの`auth` featureは新規利用向けの認証ライブラリです。defaultの`runtime` featureからLinuxのloopback HTTP/WSおよび明示TLSのHTTPS/WSSと実ファイル保存へ接続しました。[サーバー起動とCLI](server-runtime.md)を参照してください。

トークンとセッションIDはOSの乱数から32byte生成し、base64urlの43文字で扱います。保存するのはSHA-256 verifierで、生の資格情報は含みません。利用者が入力するパスワードを扱う機能ではありません。世代はUUID、日時は整数のepoch msです。旧形式の読み込みや自動変換は提供しません。

保存形式は`schema_version: 1`、`credential`、`sessions`をすべて必須とします。未初期化資格情報は`{"state":"uninitialized"}`、生成済みは`{"state":"active","record":{"generation":"UUID","verifier":[32個のbyte],"issued_ms":整数}}`です。セッションは`verifier`、`issued_ms`、`last_used_ms`を持ちます。不明な項目・version、不正な型、重複したセッション、nil世代は拒否します。上限は4MiB／4096セッションです。

Cookieは`soda_rust_session`を使用します。値はcanonicalな43文字のみ、同名重複は拒否します。HttpOnly、SameSite=Strict、Path=/、14日のMax-Ageを付け、TLSではSecureも付けます。

受理した処理は呼び出し側の取消で失わず、最大32件を直列保存します。resetは受理時から古いセッションを拒否し、同じactor内では保存失敗後も成功したresetまで閉じた状態を保ちます。失効通知は待ち行列・保存待ち・runtime終了まで所有します。runtimeはHost/Origin/cookieとWS失効へ接続し、非loopbackの平文bindを拒否します。TLS接続では明示公開host/originとSecure Cookieを使います。

保存は`AuthStorage`、失効は`RevocationSink`が担当します。runtimeは実IO adapterと接続のregistryを渡し、accepted saveのsettlementとprocess leaseを保持します。`wait_stopped`は取消安全にworkerをjoinし、cold abort/失敗も完了成功と混同しません。実ファイルはatomic renameで、fsync耐久性を保証しません。offline reset失敗は成功と表示せず、次の起動では実際のcurrent保存を検証して読みます。

```sh
./scripts/smoke --auth
```

`--auth`はlibraryの新規生成・ログイン・Cookie・保存データの再読取り・reset・logoutを独立memory上で確かめます。`--server`はrelease binary/CLIと実HTTP/WS/保存/通常再起動を確認します。現行の15入口はnative受入で、過去の比較oracleを使いません。
