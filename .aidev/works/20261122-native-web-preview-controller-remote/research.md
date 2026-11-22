# 調査 · 操作WSから接続先マシンのWebプレビューヘルパーを管理する

## F1 · 固定TypeScript版の運搬経路と主体

基準は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。`packages/server/src/composeServer.ts:815–835` は B の現在のマシン接続を引き、既存SSHリンクに別チャネルを開く。新しいSSH設定やBのプロセス起動はない。管理要求の呼出し元はA上の操作WS。`packages/web/src/store/viewerTabs.ts:20–63` は、B側で表示許可を発行し、Aの操作WSへ機器IDと表示IDを送る。A側のOriginがブラウザーPCと確認できないときはAの確認用待受で証明を取得する。

`packages/server/src/preview/ManagedPreviewHelpers.ts:20–74` の確認は B に接続しても表示一覧とOriginの照合だけを行う。attachは起動時（`:76–122`）。共用の転送用待受は管理主体Aが作り、HTTP・SSE・アプリWSの呼出しをBのプレビュー管理チャネルへ送る。停止・管理主体の終了・リンク切断は自分が所有する転送を閉鎖する（`:123–148`）。TypeScriptはキーを操作WSと表示IDから作り、機器が一致することを別に確認している。

## F2 · 現行 Rust の A/B ながれ

- `crates/server/src/runtime/machines/proxy/websocket.rs:109–184,329–365` は、Aの `Pin` によってBの端末WSチャネルを開く。Bに渡す管理OriginはAの受入時点で検証した値だけ。実ネットワーク書込みは同じ pin、ログイン、リンクと世代を検査する。
- `crates/server/src/runtime/machines/scope.rs:188–279,326–374,430–466` の `Pin` はログインと接続先の実世代を保持する。別のタブのA操作WSでも同じログイン情報ならscopeが共有される場合があるため、Pinだけでは元操作WSとB画面WSの対応は確定しない。公開された表示UUIDだけでもその対応を証明できない。
- `crates/server/src/runtime/bridge/realm.rs:37–95,133–166` の `WeakActor` はBの実アタッチメントと有効性を保つ。`runtime/panes/preview.rs:104–149,268–300` の `ManagedViewer` は表示元WS・run・表示割当てを持ち、現状のローカル取得は同じWSに限定してbridge actorを拒否する。Bの管理では、B側の表示所有者とA操作WSの関係を別に明示して、このB側権限を保ったまま開始と停止へ引き継ぐ必要がある。
- 手動CLIは `crates/sodactl/src/web_preview/helper.rs:76–103` で同じ機器scopeの既存端末WSを開き、`sodashitsu_preview_helper::run` を使う。サーバー管理では外向けの管理接続のための独立ログインやCLIプロセスを発行せず、Aの管理能力で確認した既存Bリンクと共用ヘルパーを使う。

## F3 · 共通管理、証明、停止の再利用点

`runtime/ws/preview/controller.rs:25–58,346–412,527–558` は二種の枠、同一確認と起動の集約、証明照合と枠確保、閉鎖後の所有を既に持つ。現在のローカルキーには操作WSと表示UUIDがある。B経路では機器と接続世代を加え、別経路の同名UUIDをまとめない。 `crates/preview-helper/src/probe.rs:44–86` の `Route::Machine` はscope IDと物理接続IDを既に受け取れる。AでStartの最初の書込みを許可する時点でA操作WS・Bの経路を再検査し、B上の表示取消もAの待機処理へ通知する必要がある。

候補は、Aの既存B端末チャネルの信頼済み制御情報に対応を記録する方式と、Aで発行してB画面WSで採用する専用の短命な所有権を使う方式。いずれも、ログイン共通の既存scopeや生の表示IDを正確な操作WSの代わりに使えない。公開範囲・既存チャネルとの再利用範囲・B取消がAの最初の物理書込みへ届く契約は設計で確定する。

## F4 · 検証の入口

`scripts/smoke_web_preview_gateway.py:857–890` は手動CLIでA/Bの実OpenSSH・Chromium・HTTP・SSE・WSを流し、独立したA側PTYとB側の別表示を保持できるフィクスチャを持つ。`runtime/panes/tests/preview_controller_ws.rs` と `preview_managed_local_e2e.rs` は実転送を止めたまま最初のWS書込みと物理回収を別に検査する。通常のA管理WS、既存B画面WSと上流アプリ、既存の停止・公開の保留点を使い、A側の共有枠とB側の実割当てを個別に観測する。
