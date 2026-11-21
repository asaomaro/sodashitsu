# タスク · Webプレビューの手動ヘルパー

固定TypeScript版と現在のRustの境界は [調査](research.md#実装と検証のアンカー) に記録した。状態・認証・プロトコルのタスクは独立点検を掛け、各タスクの差分と証拠をローカルにコミットする。UIと検証の追加は実装全体の点検で扱う。

- [x] T1 · ヘルパー要求・応答と表示Originを型にする。
      対象は `crates/protocol/src/web_preview` の閉じた型、`runtime/http.rs`、`http/machines/relay.rs`、`machines/proxy/websocket.rs`、`bridge/dispatch.rs`。 [A1・A2](research.md#実装と検証のアンカー)
      依存: なし
      AC: AC1, AC3
      独立点検で余分な欄・nil UUID・複数値や不正なOriginを拒否し、既存の管理Host判定と通常WSに影響しないことを確かめる。Aの公開ヘッダーの代わりに検証済みOriginだけからB向けの内部upgradeを組み立てる試験と、Bの専用認証middlewareの直後で内部型・元ヘッダーの消去を確認する試験を行う。実リレーのヘルパー応答での往復はT3以降に検証する。
- [x] T2 · 表示許可とヘルパーの同時所有をHubに組み込む。
      対象は `panes/preview`、`panes/hub`、`lifecycle::ConnectionGrant`、`auth/state.rs`、`bridge::realm` と `panes/work_binding`。 [A2](research.md#実装と検証のアンカー)
      依存: T1
      AC: AC1, AC2, AC3
      独立点検で表示先32件と33件目の `capacity`、別WSの二重接続 `preview_busy`、同一接続のID保持と期限延長、30秒直前・等号、期限切れ枠の再利用、別表示先への移動と旧ID、取消・run停止を押さえる。同じA/Bの認証と共通物理peer内で別realmを扱い、別物理peerは拒否。クリーンアップが確定ガードを再帰取得せず、通常WSの両方の認証の失効を保持保存前に検知する。
- [x] T3 · 通常WSとBの実物理書き込みにヘルパー操作を結線する。
      対象は `runtime/ws/preview.rs` と `runtime/ws/publication.rs`、既存WebSocketのCloseとpending。 [A2](research.md#実装と検証のアンカー)
      依存: T2
      AC: AC1, AC2, AC3
      独立点検で実通常WSをエンコード直後に止め、表示取消・ブラウザーの異常切断・ログアウトの認証消去とヘルパー切断が古い成功を流さないことを観察する。Bではまずヘルパーの成功をエンコード直後で保留する。物理muxを通せる間に別のB WSが表示許可の更新応答で `helper_connected` を得て割当済みを確認する。その応答を受けてからmuxの物理送出のゲートを用意し、ヘルパーの送出をそのゲートまで進める。物理peerの退役後に成功フレームが出ず、新接続で旧IDが使えないことを確認する。別画面の現在の資格は保持する。ループに1件の既存pending枠だけを使い、誤ったIDに副作用を起こさない。
- [x] T4 · 配布CLIとVueから現行表示先への接続状態を確認できるようにする。
      対象は `crates/sodactl/src/web_preview`、既存の `machines::Server` と handoff WS、`web/src/client.ts`、`PreviewViewer.vue`。 [A2・A3](research.md#実装と検証のアンカー)
      依存: T3
      AC: AC1, AC2, AC3
      CLIの引数・管理TLS/既存資格・JSONを検証する。初回応答喪失はstdout 0件・終了1、成功後の更新拒否はstdout 1件・終了1、シグナル終了は成功行の追加なし・stderr空・終了0。初回と動作中の接続喪失を自動再送しないことを確認する。10秒ごとの更新には元のIDを指定する。既存の画面を更新し、表示許可の成功と解除、接続・未接続、元画面の結果を次へ転用しない動作を確かめる。タスクの独立点検はCLIプロトコルと認証経路に限定し、表示は全体のcrossで観察する。
- [x] T5 · 隔離配布版で実Chromium、ブラウザーPCのCLI、実OpenSSHを検証する。
      対象は `scripts/smoke --preview-helper`、`scripts/machine_question_fixture.py`、`web/tests/machine-pane-questions.spec.ts` の表示許可フィクスチャ、利用文書。 [A1・A2・A3](research.md#実装と検証のアンカー)
      依存: T2, T3, T4
      AC: AC1, AC2, AC3
      異なるログインの実Chromiumと配布CLIでA/Bのrun・表示先・Origin・接続状態を照合する。ChromiumのWebSocket送信ヘッダーのOriginをCLIのJSON `origin` と比較し、接続前は未接続、接続後に30秒進めると接続中、CLI終了後の次の更新で未接続を画面から観測する。Bの確定後、物理mux送出前に実SSHを閉じ、旧scope・旧表示先・旧ヘルパーが再利用できず、新BのIDは変わりAのIDが維持されることを確認する。監視アプリ受付件数は両方0。リポジトリー外の固定コミットを配布モードで起動し、関連する候補・表示許可・機器WSの検証も行う。実装全体のcrossで点検する。
- [x] T6 · 最終レビューで指摘された資格失効の証拠を補う。
      対象は実WSでのペインrun再起動、実ChromiumとOpenSSHでの対応する画面WSだけの終了、設計上の失効境界。 [A2・A3](research.md#実装と検証のアンカー)
      依存: T2, T3, T5
      AC: AC2, AC3
      通常WSは同じ二つの接続を開いたまま実runを停止・起動する。旧両IDの照合と別runのヘルパー更新の継続を観測する。選択機器Bは現行SSHを維持したまま表示元だけを閉じ、残った別ログインのCLIが更新を拒否されて終了することを確認する。最終再レビューで関連差分を点検する。
