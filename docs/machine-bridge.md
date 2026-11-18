# マシン接続用のブリッジ（Rust版）

Rust版のサーバーは、起動時にローカルのマシン接続用ブリッジを作り、終了時に回収する。現在の対応OSはLinux。接続元のサーバーがシステムのOpenSSHを起動し、接続先のRust版サーバーとの通信を中継する。接続先の管理と読み取りは `sodactl` から行える。

`soda bridge`はサーバー間の通信に使う内部コマンドで、通常は手動で実行しない。引数は受け取らず、状態フォルダは最初の通信で指定する。サーバーと同じOSユーザーからの接続を検証し、通常のブラウザー用Cookieやログイントークンを渡す方式は使わない。

接続先で扱えるものは、ワークスペース・端末、ファイルの読み取り・検索、スキル等の調査、エージェントの観測情報。拡張アプリ、表示パネル、ファイル保存、設定変更などの中継はこの段階では対応しない。接続が切れても接続先で動く端末はそのまま継続する。サーバー自体を終了する場合は通常の終了処理となる。

新規のRust版として使うための実装であり、Node版の状態・認証・設定を自動で引き継ぐ処理は含まない。

## SSHの準備

- 両方のマシンでRust版の `soda` を起動する。接続先では、SSHでログインするOSユーザーとサーバーを起動するユーザーを一致させる。接続先のリモートコマンドから `soda` を実行できるようにする。
- 接続元のサーバーを起動するOSユーザーで、公開鍵認証またはSSHエージェントとホスト鍵の照合を設定する。パスワードの入力待ちを伴わない接続が必要になる。
- `--target` はSSHのホスト名または設定上の別名を指定する。ポート、ユーザー、鍵などの指定はOpenSSHの設定で行う。`--remote-state-dir` は接続先サーバーの状態フォルダの絶対パスを指定する。

## CLIで接続先を管理する

`--url` には接続元のサーバーを指定する。HTTPSまたはループバックのHTTPを使う。カスタムCAを使う場合は `--ca-file` に絶対パスを指定する。管理と読み取りに使うセッションは、接続元でログインしたときの `SODA_SESSION` を環境変数で渡す。

```sh
sodactl machine list --url "$A_URL"
sodactl machine add --label "開発機" --target dev-host --remote-state-dir /home/dev/.soda --url "$A_URL"
sodactl machine replace "$MACHINE_ID" --label "開発機" --target dev-host --remote-state-dir /home/dev/.soda --url "$A_URL"
sodactl machine rename "$MACHINE_ID" --label "開発機2" --url "$A_URL"
sodactl machine reconnect "$MACHINE_ID" --url "$A_URL"
```

`enable`、`disable`、`remove` も接続先の完全なUUIDを指定する。変更コマンドは受付時に操作の状態を返す。`accepted` は受付済み、`succeeded` は処理完了を示す。受付結果の `runtime_id` と `operation_id` を使って、同じログインセッションから状態を確認できる。`cancel` は結果の `cancel_allowed` が `true` の間に使える。

```sh
sodactl machine status --runtime-id "$RUNTIME_ID" --operation-id "$OPERATION_ID" --url "$A_URL"
sodactl machine cancel --runtime-id "$RUNTIME_ID" --operation-id "$OPERATION_ID" --url "$A_URL"
```

変更コマンドで操作IDをあらかじめ指定する場合は、`machine list` の `runtime_id` と `revision` を使い、`--operation-id`、`--runtime-id`、`--expected-revision` を一緒に渡す。通信が途切れて `MachineOutcomeUnknown` が返った場合は、出力されたIDで `machine status` を実行する。照会にはサーバー再起動前かつ受付から15分以内の記録を使う。

## 接続先の状態や端末を読み取る

```sh
sodactl state --machine "$MACHINE_ID" --url "$A_URL"
sodactl pane info "$PANE_ID" --machine "$MACHINE_ID" --url "$A_URL"
sodactl pane status "$PANE_ID" --machine "$MACHINE_ID" --url "$A_URL"
```

接続先とpaneは完全なUUIDを使う。接続世代が変わった場合や対象が利用できない場合はコマンドが失敗する。

開発時は `./scripts/smoke --machine-bridge` と `./scripts/smoke --machine-ssh` で確認する。後者は隔離した設定と鍵で実OpenSSH・Rustサーバー2台・CLIを動かし、PythonのParamikoを試験用SSHサーバーに使う。通信・所有・上限の詳細は[実装側の説明](../crates/server/src/runtime/bridge/README.md)にある。
