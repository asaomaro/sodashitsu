# 検証 · ローカルの現在のエージェントへキーを送る

固定製品コミット `1c743c09bdd1518d3d211846cf5c21fface75872`。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` のキー列、カーソルモード、自己指定、現在のinstanceへの入力を一次資料にした。

- AC1。配布CLIの通常WebSocketとHTTPを使い、停止中の候補を含む接頭辞の曖昧さ、完全UUIDと一意な接頭辞、現在の観測と同じinstanceを確認した。実PTYで同じrunの実行ファイルを置き換え、旧instanceへの入力は0バイト、新しいものへは指定の1バイトが届いた。実際のペインの中で同じペインの現在性を確認し、自己指定を拒否した。通常管理のキー操作を呼出し元ソケットに渡すと invalid_request になった。
- AC2。実PTYの待機・実行・承認待ちで正確なキー列を確認し、標準の上矢印とアプリケーションカーソルの上矢印を区別した。モード変更を含む未読出力の境界を実PTYで確認した。途中に未知のキーがあれば初めのキーも入らなかった。実イメージ確認を止めてログアウトし、0バイトを確認した。期限切れ、切断、次の接続と同じ接続の別要求、通常の端末入力と配置を確かめた。通常観測の混雑ではHTTP読取りだけを有界で繰り返した。
- AC3。配布Linuxサーバー・CLIの実PTYの入力を一時保留し、通常入力でバッファを埋めて、256キー分1792バイトのうち1024バイトだけ受理された。実PTYの先頭1024バイトとCLI診断を照合した。終了1、標準出力0バイト、後続バイト0。制御用の通常WSで部分・未書込み・不明の結果、送信前の切断とRPCを受け取った後の応答喪失を区別し、追加の接続と再要求がないことを観測した。

## 負の対照

固定外部作業ツリーで、最初の実書込みで未読出力を見ない変更を加えると、未読のモード制御を置いたテストが終了101になった。同じ旧モードでの4バイトの書込みを検出した。CLIの全キー事前検証から未知のキーだけを通す変更では、配布CLIの後半に未知のキーを置くテストが終了1になった。通常入力の前に終了2で返すべきところで要求がサーバーへ進み、サーバーが拒否した。変更したソースを復元後に固定版と比較し、同じツリーから再ビルドした。

```text
assertion `left == right` failed
  left: Written(4)
 right: Unwritten

[... "enter", "hyper+up" ...] returncode=1, stdout="",
error.name="InputRejected"
```

## 固定コミットの外部ビルドと起動確認

固定外部作業ツリーから `aidev smoke` を実行した。サーバーテストは一時オブジェクトのため、サーバーパッケージのテストバイナリのみデバッグ情報生成を無効にしてリンクした。配布サーバーとCLIには通常のreleaseプロファイルを使った。

Rustは共有プロトコル5件、PTY46件、サーバーの通常グラフ28件、CLI119件、管理クライアント10件で合計208件。制御用WSの8シナリオと配布版の実PTYシナリオも通過した。

配布ファイルのSHA-256は `soda` が `83eac2c17eb1cbcd6b9ee0784a15111a56c5f5e0bb7599e7dc8cb41063252ee5`、`sodactl` が `15855cfa5c5f4f706cffc083f32cd1ab102f687bd30c2603ff36569f8d992bb0`。

```text
ok controlled CLI: same socket, busy reads, ambiguous stopped peer, exact receipt, partial, unwritten, unknown, closure before/after send and no retries
ok shipped CLI: exact PTY bytes, cursor modes, working and approval, direct input, layout, own pane, local invocation permission, invalid list, stopped run and revoked login
ok physical partial: CLI reported 1024 of 1792 bytes, matching the PTY capture without replay
```
