# 調査: 専用会話の開始・送信・停止

## 調査の問い
専用の起動対象をどこで確定し、既存の起動/入力/停止ownerをどう再利用するか。GTKの編集・取消・焦点と既存閲覧の境界をどう保つか。

## 判明した事実
- F1: 固定TS参照HEAD `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/assistant/AssistantSessions.ts::ensure/launch/target/stop` をrootが直読した。device→専用workspaceの型付きbindingを用い、起動予約を保存してから起動する。再接続はlaunchRequestedを再送しない。停止/失敗後のretryは空の旧端末を保存して新規専用先を作る。`stop`は現在actor/ホストを照合し終了確認後だけbindingを外す。UUIDは名前空間で認証は通常接続。
- F2: 同TSの `assistantChat.ts::start/send/act/refresh` と `assets/bubble.js::updateChat/submit` を直読した。現在revisionとactorを確認してidleだけへ送信し、操作を一つに抑止する。送信前の本文と同じ値の時だけ確定後に消す。本文はDOMテキスト。切断でgenerationを変え、旧結果を混ぜない。モデル/人格/メディアは同じ原典にあるが今回の設定UI対象外。
- F3: Rust `operator_requests.rs::OperatorLaunch` はLocal/Machine/Resumeを共通の `panes/operator_jobs.rs::execute` へ渡す。prepare→予約と保存→commit→prepare_start/activate_checked→install→失敗時の停止回収がある。`reserve_operator_pane` はworkspace指定ならAddTab、指定なしなら新規workspace。`tasks/src/file.rs::InitialLaunch::interactive` がClaude/Codexの実行ファイル準備を担う。通常operator起動は既存project/paneとclaimが前提なので、新規専用開始の公開口は別に必要。
- F4: `domain/src/lib.rs::SessionDocument` は公開Snapshotを保持し、Wire/Viewでschema_version1+snapshotを保存する。public Snapshot/Workspaceにそのままfieldを増やすと既存typed builderと厳格な画面/bridgeのwireへ波及する。専用bindingはトポロジーと同一保存で確定し、現行保存を読む必要がある。保存方式の選択はdesignで行う。
- F5: `panes/prompt_input.rs::PromptScope/Hub::submit_prompt` と `panes/owner.rs::PromptAuthority/PromptInput` は認証/前面actor/期限/入力欄/追跡書込/Enter遅延を扱う。ownerはprotected_textに一致する本文と、改行を含む時のbracketed-pasteを要求し、通常手入力が介入すれば入力gateを失効させる。既存operatorのprompt_admissionはsessionとwaiting generationを要求するため、専用操作の認可を無差別に一般化しない。
- F6: `panes/stop_jobs.rs::State::stop_job` は現在runを照合し、handle.stop→completion待ち→終了の完全性を確認する。呼出replyの喪失でwaiterを捨てず、部分/不明終了を成功にしない。専用binding/actorの照合は今回の上位口で必要。
- F7: `desktop-assistant/src/conversation.rs::follow/Transcript` と `linux/conversation_window.rs::window` が単一管理WS、上限100件/1MiB、会話watchの失効、手動更新、窓閉鎖時worker回収を持つ。既存CLIはworkspace/pane/runを必須とし閲覧だけ。`preferences.rs::Store::device_id` はリマインダーで既に安定したインストールUUIDを扱う。

- F8: TS `AssistantSessions.ts::ownAgent/initialAgent/info` は、保存されたrequested/nameだけでactorの所有を証明せず、runtimeのstartedHereとmatchesAgentLaunchで最初を確定し、以後はinstanceIdを固定する。同じkindの別actorが出た場合はconflictで、明示adoptは別操作。本workでも専用runだけで別foreground actorを自動採用しない。

## UIの既存規範との照合
- GTK3の既存 `linux/reminders_window.rs` は明示ボタンでdialogを開き、connect_responseで確定/取消を区別し、取消/完了時に起点へgrab_focusする。通信復帰後は入力を自動再開しない。
- 実依存gtk0.18.2の一次binding `src/auto/text_view.rs::set_accepts_tab`、`src/auto/dialog.rs::set_default_response/connect_response` をrootが確認した。複数行本文はTextView、Tabは部品移動に使う設計が可能。
- TS会話のsubmitとGTKの明示dialogを比較し、本文Enterを改行に保ち送信ボタン/明示ショートカットを設け、停止確認dialogをEscで取消、背景更新や接続復帰ではfocusを奪わない方針をdesignに申し送る。

## 実装アンカー
- 起動: `runtime/operator_requests.rs::OperatorLaunch`、`panes/operator_jobs.rs::execute/reserve_operator_pane`、`tasks/src/file.rs::InitialLaunch::interactive`。
- 現行保存: `domain/src/lib.rs::Wire/View/SessionDocument`、`domain/src/operations.rs::SessionDocument::plan`、`runtime/panes/operator_jobs.rs::publish_domain`。
- 入力: `panes/prompt_input.rs::PromptScope/submit_prompt`、`panes/owner.rs::PromptAuthority/InputController::finish`。通知専用receiptの先例 `ws/notifications/reply.rs`、`reply_receipts.rs`。
- 停止: `panes/stop_jobs.rs::State::stop_job`。
- GTK: `desktop-assistant/src/conversation.rs`、`linux/conversation_window.rs`、`preferences.rs`。
- 実検証: `scripts/smoke_desktop_conversation.py`、`smoke_operator_launch.py`、`desktop_accessibility.py`。隔離X11/DBus/PTYを既存方式で利用し、実外部AIへのリクエストは使わず対話fixtureで実到達を観測する。

## 実現性 / リスクと設計への申し送り
一般端末へ無条件の入力APIを作らず、専用binding・接続・run・観測actorの全てを入力直前まで照合する。移動/削除/一般操作と競合した専用bindingは失効させ、別paneへ付け替えない。受理した起動/停止/送信の所有をHTTP/WS待機取消から分離する。結果喪失は操作IDで照会し再送しない。通常保存のoptional metadataを追加する場合も未知shape/version拒否を維持する。既存launchとpromptのownerを使うため同じ巨大機構を再実装する必要はない。
