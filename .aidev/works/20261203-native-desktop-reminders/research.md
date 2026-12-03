# 調査: Linuxデスクトップの端末別リマインダー

## 調査の問い

- Q1: TypeScript版の利用経路・配信先・権限は何か。移植すべき処理と旧形式の互換処理を分けられるか。
- Q2: Rustの予約・認証・永続化・デスクトップ・音声のどの部品を再利用できるか。
- Q3: ネイティブの入力・確認・日時・フォーカスに適した既存パターンと検証入口は何か。

## 調査対象

- 調査日2026-12-03。rootが一次コードと公式資料を直接読んだ。内部棚卸しの独立contextは探索位置の案内だけに利用した。
- Rustの変更前はmain `0368d066e8082dd20333222fc8ec45501a99dde4`。TS固定参照は `/workspaces/sodashitsu-main-live-assistant-agents` @ `176b20258b2082fa92b70abebc07e08e3023caef`。以下TSのパスはこの固定参照からの相対位置。両方の主要入力のSHA256は `evidence/research-sources.json`。
- 元repo・固定TS・稼働server・実資格情報は変更しない。以下は変更前の事実。採用する保存形式・API・構成はdesignで決める。

## 判明した事実

- F1 / Q1: TSの利用手順はローカル日時で一年以内の一回予約、モデル不要の知らせ、会話の未確認一覧、明示確認のサーバー保存。予約削除後も既着の知らせを残す（TS `docs/desktop-assistant.md:199`）。予約/到着/確認の一連の経路が移植対象で、旧JSONやRPC名そのものの再現は必要ない。
- F2 / Q1: TSの端末識別はrenderer設定から独立したインストールUUID。通常ファイル・128bytes以内を検査し、初回は一時ファイルから排他的に公開する。pane/run識別子ではない（TS `packages/desktop-assistant/src/deviceIdentity.ts:6`）。
- F3 / Q1: TS reminder APIはdeviceIdで一覧を絞り、削除・確認でも実対象のdeviceIdを照合する。deviceId自体はcredentialではない。WSの通常upgradeはauthorizeに失敗すると401、後続RPCにも現在の接続/ログインの照合経路がある（TS `packages/server/src/surface/methods/assistant.ts:79`、`packages/server/src/ws/WsServerWs.ts:128`、`packages/server/src/ws/WsGateway.ts:183`）。独立した端末秘密鍵の仕組みは存在しない。
- F4 / Q1: TSのSchedulerはserialized mutateで予約を一回無効化し、runへ見出し・本文・deviceIdを複製する。確認はrunの属性を再照合し、予約を消してもrunを消さない。reminderの実行は本文を返してsucceededになるだけで、モデルを起動しない（TS `Scheduler.ts:124,176`、`composeServer.ts:795`）。
- F5 / Q1: TSのデスクトップは5秒更新、generationで旧接続の結果を無視し、disconnectで一覧を消す。save/remove/ackは一回送信して読み直す。seen setは512件（TS `reminders.ts:9,30,50,85`）。この上限の追従をRustの受入条件にはしない。未確認の消失や無制限保持を避けるため、Rustの保存上限・満杯時の扱いをdesignで決める。
- F6 / Q1: 新着は `main.ts:736` からnotifyBubble→speakNoticeへ進む。音声有効・ミュート・終了等を検査し、本文を定型の人格文言で読む。reminderのpayloadにはnotice IDがなく、通常通知の要約モデル待ち経路には入らない。音声と表示は関連するが、一覧の読取り/確認は音声の成功を条件にしない（TS `main.ts:403,499,736`）。
- F7 / Q2: Rustの一般予約ActionはAgent/Commandだけで、strictなtagged serde、Document schema_version=1、128jobs/500runs。HTTP GETは全Documentを返し、通常のWeb/TUIも現在の型を読む。既存Actionにreminderを足すなら全consumerの変更が必要（`crates/schedules/src/definition.rs:120`、`state.rs:7`、`state/wire.rs:8`、`crates/server/src/runtime/http/schedules.rs:60`）。リマインダー用の現行公開APIはまだない。
- F8 / Q2: 既存予約はBrokerの有界変更キュー→単一Owner→Storeで保存後にwatch公開。callerが離れても受理した変更を所有する。保存はruntime Filesのwriter/OperationPoolと通常の置換を使用し、結果不明と失敗を区別する（`runtime/schedules.rs:16,70`、`schedules/owner.rs:43`、`schedules/store.rs:35`、`runtime/storage.rs:1061`）。同じ永続化基盤を再利用できるが、現在の予約自体に未実装のreminderをあるものとして扱わない。
- F9 / Q2: Native CallerGrantは実AuthServiceとsessionに属し、現runtime・Running・有効ログインを検査する。`with_held_login` は現在ログインを保持して公開/キュー投入できる。HTTP schedulesのadmitはactorを拒否し、cookie認証と有界bodyを先に検査する（`runtime/caller.rs:11,23,46`、`runtime/http/schedules.rs:26`）。同じ認証済みprincipalが任意の配信namespaceを指定できることと、二つの通常UIが一覧を混在させないことは別の性質。deviceIdによる秘密の分離は主張しない。
- F10 / Q2: Native GUIはgtk crate0.18.2 / GTK3を利用する。現環境 `pkg-config --modversion gtk+-3.0` は3.24.41。GTK4ではない。settings/notices/conversation/screenshot/portraitを別サブコマンドで開き、通常のloopback URLとSODA_SESSIONを使用する。設定はstrict schema1のdesktop.jsonにserver_originだけを持つ（`crates/desktop-assistant/Cargo.toml`、`src/main.rs:30,116`、`src/preferences.rs:18,46`）。既存のデスクトップインストールUUID保存は未実装。
- F11 / Q2: GTKはmain thread、非同期処理は専用Tokio threadとoneshot cancel/join。settingsはbounded mpscとwatchで保存/再読込状態を表示する。通知は確認dialog・消えた行からのフォーカス回復を実装済み。conversationはpane/run対象の読取専用であり、reminderをそこへ混入するには新しい明示入口が要る（`main.rs:93,342`、`linux/settings_window.rs:72,139`、`linux/notice_detail_ui.rs:521,625`、`conversation.rs:188`）。
- F12 / Q2: ローカル音声はPython COREをRust Workerが起動して合成し、play_wavがaplayで再生する。`soda voice speak` は絶対パスのpython/assets/runtime/data/core-version/speaker/text/deviceを受け、signalで開始・合成・再生を取り消して子を回収する。serverへの合成依頼やLLMを必要としない（`crates/server/src/runtime/voice/mod.rs:71,114`、`voice/player.rs:72`、`src/bin/soda/voice.rs:17,160`）。Python素材を変更する必要はない。GUIの音声設定・呼出し・所有接続への取消結線は未実装。
- F13 / Q2: 実音声の既存検証はCORE0.17.1→WAV→ALSA file/nullのPCM比較と停止/回収を行う。ユーザーのスピーカーに出さない。COREの所在はSODA_TEST_VOICE_HOME、PythonはSODA_TEST_VOICE_PYTHONで試験指定できる（`scripts/smoke_voice_python_worker.py:17,86`、`smoke_voice_alsa_playback.py:17,27,51`）。このworkで実GTK→実CLI→合成/再生まで追加観測する必要がある。

## UIの規範と日時

- U1: [GNOME HIG Dialogs](https://developer.gnome.org/hig/patterns/feedback/dialogs.html) は利用者操作から開く親付きdialog、キャンセルと肯定操作、Escape取消、破壊操作以外の既定操作、意図した初期focusを示す。新着による自動dialogで焦点を奪わず、一覧内の新着表示と明示的な本文表示に使う。
- U2: [GTK3 Dialog](https://docs.gtk.org/gtk3/class.Dialog.html) はmodal、response、delete-eventを提供する。既存native notice detailの確認dialog/復帰処理と一致する。フォームを閉じることを保存と解釈しない。再入するrunの使用と非同期更新の干渉はdesignで具体化する。
- U3: [GNOME Text Fields](https://developer.gnome.org/hig/patterns/controls/text-fields.html) のラベル・キーボード操作・入力検証を参照し、既存settingsのラベル付きEntryと操作中無効化を再利用する。[GTK3 Calendar](https://docs.gtk.org/gtk3/class.Calendar.html) は日付選択を提供するが時間は別部品。日時Entry/Calendarのどちらにするかはdesignに残す。GTK4 Calendar APIをそのまま使わない。
- U4: [GLib DateTime.new](https://docs.gtk.org/glib/ctor.DateTime.new.html) は存在しない夏時間を丸め、曖昧時刻は標準時間を採る。[TimeZone.find_interval](https://docs.gtk.org/glib/method.TimeZone.find_interval.html) はStandard/Daylightで重複を判別でき、欠落は-1となる。glib0.18.5にnew_local/TimeZone.find_intervalのbindingが実在する（cargo registryのauto/date_time.rs:91、auto/time_zone.rs:55）。黙って丸めず、入力との往復検査または明示説明をdesignで選ぶ。日時をUTC millisecondsとして保存することと、GUIのローカル入力解釈を分ける。

## 影響範囲 / 実装アンカー

- A1: `crates/server/src/runtime/{http.rs,caller.rs,schedules.rs,storage.rs}` と `runtime/schedules/{owner.rs,store.rs}` — auth/admission/受理後所有/永続化/停止の参照起点。新しいreminder状態の公開形式・保存場所・ownerはdesignで確定する。
- A2: `crates/schedules/src/{definition.rs,state.rs,state/wire.rs}` — 既存の厳格な一般予約定義。Action追加の波及を評価する参照先。
- A3: `crates/desktop-assistant/src/{main.rs,preferences.rs,notices.rs,conversation.rs}`、`linux/{settings_window.rs,notice_detail_ui.rs}` — 専用worker、接続先、GUI操作/確認/焦点/取消の再利用起点。
- A4: `crates/server/src/bin/soda/voice.rs`、`runtime/voice/{mod.rs,player.rs}` — 既存CLIの音声呼出しとsignalによる回収。新規の音声providerやPython実装を発明しない。
- A5: `scripts/smoke_desktop_connection_settings.py`、`smoke_desktop_notices.py`、`desktop_accessibility.py`、`smoke_schedule_runtime.py`、`smoke_voice_alsa_playback.py` — 隔離server/auth/X11/AT-SPI/実予約/ALSAの試験起点。今回用E2E自体は未実装。
- A6 / TS: `packages/desktop-assistant/src/{deviceIdentity.ts,reminders.ts,assistantRpc.ts,main.ts}`、`packages/server/src/surface/methods/assistant.ts`、`packages/server/src/schedule/Scheduler.ts`、`packages/server/src/composeServer.ts` — F1〜F6の処理単位の参照。旧wire/saveは移植しない。

## 実現性 / リスク・実装時の注意

- 既存GTK3・認証・persist・音声CLIで実現可能と判断する。最大の結合点は「受理した保存の所有」「期日と削除の直列化」「未確認の保持上限」「接続を失った音声の停止」。これらを独立taskcheck対象にする。
- 保存済み到着を削除した予約から再構築しない。到着とonce消費を別々に保存するとクラッシュ時に重複/欠落を作る。新規リマインダー公開形式は現在形式だけを受け、旧TS形式を読む機能を含めない。
- 完了不明のsave/remove/ackを自動再送しない。UIのbusy制御と読み直し、旧generation遮断、認証エラーと通信断の扱いを明文化する。認証済みGETの再試行とmutation再送を混同しない。
- 音声を明示無効にでき、合成/再生の失敗とリマインダー保存/確認の失敗を分離する。無制限の新着音声キューや再取得ごとの読み上げは避ける。停止時にはsodaの親だけでなくPython/aplayの実回収まで観測する。
- 一般予約・通常通知の型を安易に広げず、影響を受けるconsumerを閉じる。GTK4への切替・新ランタイム・移行処理は必要ない。既存のrelease targetを再利用する。

## designへの申し送り

- 独立した配信namespaceと既存ログインの権限で十分。ユーザー判断が必要な新しい権限体系・旧設定互換は導入しない。インストールIDを普通のサーバーprincipalと混同しない。
- 保存モデル/API/有界キュー/期日処理/ack/delete競合、UTC/local日時、UI入口、音声の明示設定と停止方法を確定する。単一の利用work内で3程度の粗いtaskにまとめる。
- 専用会話の送信/音声provider設定全般/キャラクター動作は今回対象外。会話へのreminder閲覧入口をどこに置くかは、現在の読取専用conversationに依存しない形も検討する。
- 受入は実server＋GTKで予約/削除/到着/確認/再起動/別インストール/無認証/結果不明/失効/音声の実経路を通す。独立最終reviewとcommitted外部worktree正式smokeを省略しない。
