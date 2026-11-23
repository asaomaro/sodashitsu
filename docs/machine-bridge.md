# マシン接続用のブリッジ（Rust版）

Rust版のサーバーは、起動時にローカルのマシン接続用ブリッジを作り、終了時に回収する。現在の対応OSはLinux。接続元のサーバーがシステムのOpenSSHを起動し、接続先のRust版サーバーとの通信を中継する。ブラウザーと `sodactl` から接続先を管理できる。

`soda bridge`はサーバー間の通信に使う内部コマンドで、通常は手動で実行しない。引数は受け取らず、状態フォルダは最初の通信で指定する。サーバーと同じOSユーザーからの接続を検証し、通常のブラウザー用Cookieやログイントークンを渡す方式は使わない。

接続先で扱えるものは、ワークスペース・端末、ペインからの質問、ファイルの読み取り・検索、スキル等の調査、エージェントの観測情報。拡張アプリ、表示パネル、ファイル保存、設定変更などの中継はこの段階では対応しない。接続が切れても接続先で動く端末はそのまま継続する。サーバー自体を終了する場合は通常の終了処理となる。

新規のRust版として使うための実装であり、Node版の状態・認証・設定を自動で引き継ぐ処理は含まない。

## SSHの準備

- 両方のマシンでRust版の `soda` を起動する。接続先では、SSHでログインするOSユーザーとサーバーを起動するユーザーを一致させる。接続先のリモートコマンドから `soda` を実行できるようにする。
- 接続元のサーバーを起動するOSユーザーで、公開鍵認証またはSSHエージェントとホスト鍵の照合を設定する。パスワードの入力待ちを伴わない接続が必要になる。
- `--target` はSSHのホスト名または設定上の別名を指定する。ポート、ユーザー、鍵などの指定はOpenSSHの設定で行う。`--remote-state-dir` は接続先サーバーの状態フォルダの絶対パスを指定する。

## ブラウザーで登録・切替する

1. 接続元の操舵室にログインし、ヘッダーの「接続先の管理」から「接続先を追加」を開く。名前、SSHの宛先、接続先サーバーの状態フォルダの絶対パスを入力する。
2. 「確認へ進む」で内容を確認して「接続して登録」を押す。処理の完了は「状態を確認」で操作IDを照会する。応答が途切れた場合も、同じIDで状態を確認できる。記録は同じログイン中に最大8件、受付から15分間参照できる。
3. ヘッダーの「接続先」から接続済みの行とワークスペースを選び、「切り替える」を押す。未保存の編集や結果未確定の操作がある場合は確認画面で移動先を確かめる。保留した操作は元の接続先と操作IDを最長15分表示する。

物理接続だけが切れた場合は、同じ接続先の同じ実行主体に復旧すると、端末画面を保ったまま入力を再開する。別のサーバープロセスに変わった場合は、対象を選び直す。切断中も接続先の画面を確認でき、「このPCへ戻る」で接続元へ切り替えられる。現在の接続先を無効化・削除するときは、「状態確認で完了を確認したらこのPCへ戻る」も選べる。

接続先のファイルは、プロジェクトフォルダが設定されていれば読み取りと検索を利用できる。プロジェクトの規約・スキルと、実行中のペインの担当情報も接続先から取得する。拡張アプリや追加ビューを含むタブを閉じる操作は、その接続先の操舵室で行う。

接続先のワークスペースを開いている画面では、そのマシンのペインで実行した `sodactl ask` に回答できる。接続を復旧した画面は、発信元にまだ残る質問を読み直す。 [質問の書き方と回答](pane-questions.md)

ワークスペースなどの変更を送る前に接続先が利用できなくなった場合は、接続失敗を表示する。送信後に結果を確認できなかった場合は結果不明を表示し、自動では再送しない。その場合は、接続復旧後に一覧や端末の出力で変更が反映されたかを確認する。

## SSH先の端末へ画像を貼り付ける

接続先の稼働中のペインを選び、端末で画像を貼り付けます。PNG、JPEG、GIF、WebPの16 MiBまでに対応します。接続先で `clipboard-images` に画像を保存し、同じ実行へ絶対パスを一回入力します。入力待ちのキーがあれば順番を保ちます。

保存とパスを返す処理は、開始した接続と実行に結び付きます。機器・ペイン・実行を切り替えたときは、前の選択に属する未確定の画像と入力を破棄します。すでに接続先で確定したファイルは、ほかのクリップボード画像と同じ保管期限で回収します。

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

開発時は `./scripts/smoke --machine-bridge`、`./scripts/smoke --machine-ssh`、`./scripts/smoke --machine-web` で確認する。SSHとブラウザーの試験は隔離した設定と鍵で実OpenSSHとRustサーバー2台を動かし、PythonのParamikoを試験用SSHサーバーに使う。ブラウザー試験は、VueのビルドとRustから実際に配信されたJS・CSSを照合し、Chromiumで接続先の管理・切替、PTY、ペインの質問、読み取り専用ツール、接続先の再起動を検証する。 [通信・所有・上限](../crates/server/src/runtime/bridge/README.md)

検証環境は Linux の同一 OS ユーザー内で隔離している。実 Unix ソケットから得た UID と想定する所有者が異なる場合の拒否を確認した。異なる OS アカウントで起動したプロセス同士での検証、Linux 以外の実機検証、正式なメモリー・CPU 比較は今後の検証範囲に残る。後続の作業先固定や操作委譲は、それぞれの権限確認を実装してから利用できる。
