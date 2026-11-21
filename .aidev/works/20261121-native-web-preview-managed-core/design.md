# 設計 · 手動・自動で共有するRustプレビューヘルパー

## 管理接続とWebSocket

`crates/management-client` に `sodactl::ws_client` のフレーム処理を移し、現在upgrade済みの任意の `AsyncRead + AsyncWrite + Unpin` で `Socket<IO>` を作れるようにする。Soda WebSocketの最初のテキストを、`event: "welcome"` と現行のサーバーが発行した非ゼロの正規 `connection_id` UUIDの二項目に限定する。項目は実際の通常WS・機器WSの最初のフレームから受け取る。別の機器scope IDとは別のため比較せず、誤形式は操作を送る前に拒否する。要求と返信の同じ要求IDと上限、決められた通知・エラーの扱い、Ping/Pong、開始期限と返信期限を既存のロジックで検証する。手動CLIのHTTP Upgrade用のReqwest、現在ログイン、origin、機器選択はCLIに残す。CLI wrapperは同じSocketとwireメソッドで会話操作を含む既存呼出しを扱う。共有ライブラリはHTTPの依存やログイン情報を追加しない。[調査 R2](research.md)

先行の `Socket::call_with_start` と同じ `Result<Option<Value>, CallError>` を共有する。 `Ok(None)` は開始前の期限で未送信、`Unsent` は準備までの拒否、`Transport` は途中以降の不明、`InvalidReply` は相関・形式が不正、`Rejected(code)` は現行相関したRPCの拒否を示す。開始前の失敗には今回の要求の `start_send` を行わないことが条件で、実書込みは0件。 `start_send` が転送をバッファした時点から、物理書込みを確認できない場合も結果不明にし、正の書込み後の期限・切断・応答不正では確定拒否を合成せず、そのアプリ書込みを再送しない。両期限は等号を含め無効とする。現在の応答の方式を変更しない。[調査 R2](research.md#r2--現行rustの信号と制限)

共有Socketは `start_send` の直前から追加の送信を禁止し、同じ要求IDの成功または確定拒否が返った場合だけ利用を再開できる。保留中の未来を呼出し元が破棄した場合も、バッファに残った旧要求を次の呼出しで流さない。実TCPで期限切れと途中取消を別々に作り、同じSocketを再利用しても旧要求が0件であることを観測する。

## 一つのヘルパー処理

`crates/preview-helper` へ既存のgateway、転送、Control、Sessionと割当ての検証を移す。独立した代替管理接続を渡す境界は `Rpc` とし、プレビュー用の閉じたメソッド、パラメータ、開始・返信期限を受け取る。既存WSを使う実装は共通Socketを呼ぶ。認証済みの別経路も同じ開始・終了・不明・拒否の契約を満たす。手動CLIでは引数、既存HTTP接続、OS signal、標準出力、現行のエラー表示だけを担当する。[調査 R1・R2](research.md)

共有入口 `run` は接続、表示先UUID、停止future、準備済みコールバックを受け取る。 `preview_helper_attach` の現行割当ての本文を厳密に読み、返った表示IDが入力UUIDと一致し、親Originが既存のHTTP/HTTPSの制約を満たした後だけ、一回通知する。親Originの値は管理サーバーの割当て応答にある実ブラウザーの値が出所で、CLI独自のURLやHTTP接続先URIとは置き換えない。通知は型付き `Attached` の `viewer_id`、`helper_id`、`target`、`origin` を渡す。引数パス、URL設定、ログインtokenや標準出力は入口に含めない。実行からの戻りは制御終了と全gatewayの終了を待つ。途中停止、管理経路終了、開始時に割当てを得られない場合は待受を残さない。試験では期限を進めて監視と待ち直しの順を観測できるが、配布の固定値は変更しない。

上流のHost、Cookieとブラウザー認可、現在のiframe、HTTP・SSE・WS、ポートごとに扱う依頼、サイズ・同時枠・各期限を現行実装から再利用する。Controlは同じヘルパー接続に一回のRPCだけを出し、閉鎖の枠と制御から転送の容量枠を分ける。状態の確証がある容量拒否だけ従来の一度の待ち直しを使う。SSEやアプリWSの終了、保留中の準備・転送の回収は現在の所有IDごとに行う。 `preview_helper_active` は同じ管理WSの現在応答を使い、一覧に無い依頼だけを閉じる。[既存の転送契約](../20261121-native-web-preview-gateway/design.md)

## 試験

- AC1。手動CLIは既存の `./scripts/smoke --preview-gateway` で確認する。B1だけを閉じた後のB2の同じWSと、Bの実SSHを切った後のAのWSとPTYを確認する。
- AC2。共有入口をアプリ側CLIを経由せずテストのRustプログラムから使う。独立した接続の制御役が既知UUIDの割当てとローカル上流を用意し、元のポートと接続が停止または管理経路喪失で回収されることを別々に観測する。別UUIDと不正Originでは成功通知が無いことも確認する。
- AC3。既存のWS fixtureは手動のHTTP Upgradeを検証する。共有ヘルパーでは実TCPの相手役で従来と同じRPC内容、上限、期限、非再送を確認する。元fixtureの失敗条件と物理観測を維持する。期限前と等号でReadyを変える実ソケット試験では、期限時の今回の書込みを0件とする。ヘッダー32KiBやアプリ枠などの境界試験では等号までの動作と超過拒否・回収を既存の境界観測で照合する。送信した書込みの返信を閉じるRPCの試験では実受信1件で終わる。状態が確定した容量拒否では一回の待ち直しで、受信要求は元の一回を含め最大2件。別の管理接続を注入する試験でも各開始・送出・閉鎖を回数とIDで照合する。
- AC4。新しい `./scripts/smoke --preview-helper-core` は共有libと管理アダプターの試験、配布CLIの既存試験、AC1を同じリビジョンのreleaseで実行する。共有Rustの呼出しは試験プログラムを用い、製品の自動起動用の外部APIを追加しない。
