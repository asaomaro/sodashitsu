# タスク · 受け取った通知の作業要約を見て、同じ担当に返信する

## 実装方針

[要件](requirements.md)と[設計](design.md)の一連の操作を一つのworkにする。通知要約の設定から配布VueとGTKに表示し、同じ通知からGTKで明示送信する。現行性・保存・所有に触れる各タスクは実装側が検証し、別コンテキストで点検した後にローカルコミットする。試験と文書の追加はcrossで見る。変更済みのすべての画面と実書込みを独立最終レビューする。

## 作業順序とテスト方針

下の依存行に従う。確定設定と共有生成を先に通してから、通知の見出し・返信の両方を現行の画面と接続する。直前の通知workの確定版から始める。固定TSは挙動比較の資料に使い、Rustの通常APIを操作する。

- 既存の隔離モデルfixtureを使用し、Claude CodeとCodexの起動引数、資料、出力、タイムアウト、実子孫回収を見る。別々の通常管理WSと実PTYで、モデル利用0、共有一回、会話要約と合わせて2枠、128件・満杯・期限、設定変更と最終確認時の失効を観測する。会話キャッシュ／再開台帳の状態と作業PTYの入力を比較する。五つの節が各資料の内容を反映し、取得していない検証を成功とせず、存在しない参照・欠けた節を拒否することを確かめる。同じ認証済み応答の資料IDがGTKで表示した実資料に一対一で対応し、部分・古い・未取得の表示と、同じ会話から取得した既存要約だけを照合する。
- 配布Vueと実Chromiumではループバックの試験サーバーを使い、DOM・フォーカス・送受信フレーム・実ブラウザーの通知許可およびNotification API呼出しを観測する。OS条件成立から15秒以内の一回、許可なし、簡潔な配信後の現行一言への実DOM更新とOS追加0、消滅・切断・初期同期の重複0を検証する。結果の描画完了をDOMで待ち、通知・run・報告元と作業場所・設定・接続の個別の失効で、トーストと履歴から一言を消すこととOS通知の追加0を確認する。OSの配信デーモンや実利用者アカウントの動作確認とは区別する。
- 実Chromiumと実GTKを同じ通常サーバーに同時接続し、同じworkspace・通知UUIDの要約を両方から要求する。fixture固有の一言がChromiumのDOMとGTKのアクセシビリティツリーの両方に描画されたことを確認し、同じ通知に対するモデルプロセスの起動回数が正確に1回であることを記録する。
- GTKでは隔離X11／Xvfb、アクセシビリティツリー、実キーボードを使う。実デスクトップ版で作業要約・原文・編集・再生成・フォーカス・送信結果を観測し、実PTYの本文と確定キー、想定外の入力0を記録する。表示後に通知・元担当・会話・作業場所・run・設定を変え、生成結果と返信案を外し、送信を無効にし、本人が編集した本文を保持することを観測する。キーパッドEnterを含むキー操作で初期焦点、元の行がある場合の復帰と消えた場合の見出し、破棄・置換確認の取消、編集欄の改行を観測する。返信案を取り込んで編集し、置換取消・遅着・再生成のそれぞれで本文が維持され、新しい案へ変わるのは置換を明示確認した時だけであることを確かめる。通常の配布TUIは外側TTYで同じ通知から同じrunへ移り通常キーを送る。実OpenSSHアタッチで待機の既存導線と、新規APIの直接呼出し拒否を確認する。
- 受理前拒否と完全送信、受理後に本文だけが書けた部分送信と結果不明を分け、GTKの各表示と実PTYの受信を突き合わせる。別に、空欄の確認後から最初の実書込みまでに、同じpane・run・担当の画面を、入力を受け付けない描画と、引き続き入力可能だが他の文字列が入った入力欄へそれぞれ変える。両方で実PTYに届く返信本文と確定キーがともに0であることを確認する。資格失効、完全書込み後の応答喪失、再接続も制御する。部分書込みを確定し、その書込み自身で通知行が退役した後の最終応答を落とす試験と、受付応答を落とす試験を別に行う。同じ認証済みセッションで再接続し、元の宛先と試行UUIDで、処理中に `pending`、確定後に `partial` と実PTYで観測した正確な書込みバイト数を取得する。確定キー・別の端末や担当への切替・再送はすべて0。別セッション・改変UUID・期限切れの場合は結果の取得を拒否し、結果不明を保持する。元のrunを指定して既存端末を開き、runや担当を取り替えた場合のフォールバック0を観測する。通知を跨がず二重送信を抑止し、別の新しい現行通知へは通常の明示返信ができることも見る。
- 現行照合・一回の受理のうち該当するガードだけを外した負の対照を隔離先でビルドして、旧結果または余分なPTYバイトをテストが検出することを確認する。修正後の再実行と対照の生出力を記録する。コミット済み候補は作業フォルダ外の別worktreeで起動し、通常のrelease配布版・隔離state/port・fixtureを用いる。 [ブラウザーの観測](../../conventions/e2e-observe-browser.md) [回帰テストの対照](../../conventions/regression-negative-control.md)

## タスク

- [x] T1: 認証済みローカル管理接続で会話要約の設定を確定保存し、VueとGTKへ同じ改訂を渡す。
      対象: `crates/protocol/src/agent_summary.rs`、`crates/server/src/runtime/ws/conversation.rs`、`runtime/displays/settings.rs`、`runtime/agent_summary/executor.rs`、`web/src/components/ConversationSummary.vue`、`web/src/client.ts`。設計R4・R6。
      依存: なし
      AC: AC1, AC3
      点検: 二つの通常接続、確定前後、書込み応答喪失から読戻し、未知schema・不正値、既存のリモート設定とローカルの既存要約操作、認証とアタッチ。
- [ ] T2: 同じ現行通知に一回の読み取り専用作業要約を共有する。
      対象: `crates/server/src/runtime/agent_summary/jobs.rs`、`executor.rs`、`crates/server/src/runtime/agent_usage.rs:170` の `read_summary_record`、`crates/agent-usage/src/source/conversation.rs`、`runtime/panes/notifications.rs`、`runtime/ws/notifications.rs` と `publication.rs`。設計R1・R3・R4。
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: 元担当、会話とPJ、確定設定の束を各境界で確認する。通知と会話の同時枠、待ち満杯・期限・停止と子孫回収、同時再試行、遅着、取得できない資料、応答キュー手前の失効、agent_id、受信済みの通知理由と実際の会話抜粋、固定の五つの節と資料参照を含める。認証・現在性の確認後に結果と同じ資料集合を返し、表示する資料の存在しないIDは拒否する。フック生ペイロードと未取得資料の補完は0。既存会話要約・台帳の書込み0を照合する。
- [ ] T3: 配布Vueのトーストと履歴に同じ一言を載せ、OSへ一度配信する。
      対象: `web/src/notification-delivery.ts`、`web/src/notification-history.ts`、`web/src/components/NotificationToasts.vue`、`WorkspaceNotifications.vue` と `WorkspaceSession.vue`、`web/tests/notifications.spec.ts`。設計R2・R3・R6。
      依存: T2
      AC: AC2, AC3, AC-I5
      点検: OS条件成立から15秒での代替と現行行の一言へ遅着更新、別経路・通知・改訂・物理接続からの古い応答と、描画済み見出しの消去、許可・前面・開く操作、OS通知の重複0を確認する。
- [ ] T4: GTKで通知の詳細を確認し、編集した返信を同じ元担当へ一度送る。
      対象: `crates/desktop-assistant/src/notices.rs` と `main.rs`、`crates/protocol/src/notifications.rs`、`crates/server/src/runtime/ws/notifications.rs`、`runtime/notifications.rs`、`runtime/panes/notifications.rs`、`crates/server/src/runtime/panes/owner.rs:452` の `BindingRun::fork_notice_with_report`、`runtime/panes/prompt_input/scheduled.rs`、`runtime/lifecycle.rs` の `ConnectionGrant::same_session`。設計R2・R3・R5・R6。
      依存: T2
      AC: AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 実GTKで送信ボタンを押し、本文と確定キーを別々に観測する。現行の空欄、通知と正確な担当の洗替え、キュー受理の前後、二接続の競合、最初の書込み直前に同じ担当が入力不可または入力可能な非空欄へ描画した場合の本文・確定キー0、本文後の入替え、受付応答喪失と、受付済み部分書込みで通知行が退役した後の最終応答喪失を別々に確認する。同一セッションから同じ試行の `pending` と正確なバイト数を持つ `partial` を読み、別セッション・期限切れの拒否と再送0を確認する。128件満杯と期限の結果、元の端末を条件付きで開く操作、各結果表示、再試行と再起動を確認する。
- [ ] T5: 隔離した配布版で一連の操作をスモークし、手順と結合証跡を残す。
      対象: `scripts/smoke`、`scripts/smoke_agent_conversation.py`、既存通知のChromium・GTK・TTY・SSHテスト入口、`docs/agent-reports.md` と `docs/tui.md`。設計R1〜R6。
      依存: T1, T2, T3, T4
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 同一サーバー・workspace・通知UUIDの一言を実Chromiumと実GTKで同時に観測し、fixtureの描画とモデル起動1回を同じ試験の記録に残す。実画面、実PTY、実OpenSSHと配布TUIの通常入口の証跡を集める。固定TSの観測条件と採用したRustの差分を表で残す。単体・対象回帰・配布の起動確認を一度ずつ実行し、最終独立レビューへ渡す。完了時は親T8.17と該当の画面入口に証跡を渡す。
