# タスク · SSH接続先のペイン質問

- [x] T1: Bの通常質問Brokerに現在のTerminalClient attachの画面を登録する。
  対象: crates/server/src/runtime/{bridge/realm.rs,bridge/peer.rs,bridge/service_tests.rs,bridge/service_tests/pane_questions.rs,http.rs,lifecycle.rs,ws.rs,ws/questions.rs,questions.rs,panes/question.rs,panes/owner.rs,panes/tests/pane_questions.rs,panes/tests/pane_question_ws.rs}
  依存: なし
  AC: AC1, AC2, AC3
  点検: 通常ログイン・実TerminalClientの別、同じactorとgrantの一致、attach失効と質問の発行・公開・最初の結果。
  検証: actual bridgeと実PTYで、TerminalClientで登録・回答しsummaryを拒否。旧actor、旧run、重複、違う受信元では確定しない。最後の画面を失効した直後は非同期掃除より前でもno_screen。ローカルの回答・取消・期限・CLI切断を回帰する。
- [x] T2: Aの既存WSスコープで質問の有界メッセージと往復の同期受付を結線する。
  対象: crates/machines/src/control.rs、crates/server/src/runtime/{bridge/test_client.rs,http/machines/relay.rs,lifecycle.rs,machines/proxy.rs,machines/proxy/websocket.rs,machines/scope.rs,machines/scope/tests.rs,machines/scope/tests/pane_questions.rs,ws.rs,ws/questions.rs}
  対象: web/src/machine-model.ts、web/tests/machine.test.ts、web/dist/assets/app.js
  依存: T1
  AC: AC1, AC2, AC3
  点検: 持続するscope、ログイン、現在のmux、実socketの寿命、サイズと操作別の枠。
  検証: 各5,000文字の日本語を持つ二つの編集欄をAからBへ転送する。AとBそれぞれのWSで49,409バイトのRPC全体を拒否する。49,153バイトに調整した `answers` オブジェクトはRPC枠内でBが拒否し、元の保留に現在の接続から有効な回答を一回できる。16,385バイトのpane_inputと同サイズの他メソッドはAの追加枠で拒否し、PTYへの入力が無いことを確認する。Aの物理送信・画面transportの直前にscopeまたは資格を失効させ、両方向を拒否する。通常の入力・ping・切断回収を維持する。
- [x] T3: 接続先を表示中の通常Vueで同じ質問画面を使う。
  対象: web/src/{client.ts,components/WorkspaceSession.vue}、関連web/tests/、web/dist/assets/app.js
  依存: T1, T2
  AC: AC1, AC2, AC3
  点検: 現行機能と対象セッションだけで購読し、一覧、他マシン切替、離脱中の以前の応答で表示が混ざらないこと。
  検証: A/Bの切替で質問の取得先・表示が変わり、再接続時は現在の表示に収束する。現在の質問ダイアログとキーボード、端末への入力分離を既存回帰で確認する。
- [x] T4: Linuxの隔離配布ビルドで実OpenSSH、実CLI、通常Vueを受け入れる。
  対象: scripts/{smoke,machine_question_fixture.py}、web/{playwright.machine.config.ts,tests/machine-pane-questions.spec.ts}、docs/{pane-questions,machine-bridge}.md、親台帳
  依存: T1, T2, T3
  AC: AC1, AC2, AC3
  点検: 全体点検と独立最終レビュー。
  検証: Aの二つのブラウザー画面をA表示とB表示に分ける。固有のAの質問はAのDOMにのみ、固有のBの質問はBのDOMにのみ出る。Bを選ぶ前と最後のB画面失効直後はBの実CLIへno_screenが返る。Bに30KiBの回答を返し、その内容がブラウザーのpane_inputフレームや端末出力に混ざらないことと、CLIの1回の結果を照合する。未確定時に切断して再接続した画面は保留を再表示し、元CLIへ初めて1回答を返す。確定後に画面の応答だけを落とした場合は元CLIの1回答を確認し、再接続後の旧IDへの回答を拒否する。取消はscreen_cancelled、期限はtimeout、元run終了はCLIが受信可能な場合のpane_ended、CLI切断は画面の保留消失を確認する。
- [x] T5: 全サーバー試験で確認したLinuxの子プロセス終了観測を安定させる。
  対象: crates/server/src/runtime/project_exec/broker/tests.rs
  依存: T4
  AC: AC3
  点検: 検証コードの修正を全体レビューに含める。
  検証: 子の終了前に開いた実 `/proc` のファイルを終了後に読んだ `ESRCH` を、プロセスが消失した結果として扱う。従来の実子reap・同じグループの停止・次の実行枠の検証を維持し、全サーバー試験を再実行する。
- [x] T6: 最終レビューで特定した実SSHの受け入れ証跡を補う。
  対象: web/tests/machine-pane-questions.spec.ts
  依存: T4
  AC: AC1, AC2, AC3
  点検: 最終レビューで修正の差分を再点検する。
  検証: 49,153バイトの回答オブジェクト、10,001文字の編集欄、49,409バイトのRPC、16,385バイトの端末入力と通常RPCを実SSHに接続した画面から試す。元のBの表示と保留は有効な回答で確定できる。別にBの保留と画面を持ったままAへ切り替え、旧画面を閉じ、選び直したBの画面から同じ質問IDとrunへ一回回答する。

## テスト方針

固定TypeScript版のリレーの質問試験と実装を参照し、現行RustのBローカルソケット、現行のSSH認証・スコープ、既存ダイアログを使う。追跡済み資産を再生成して配布バイナリと照合する。状態の回収や権限の不具合の回帰には、該当ガードを外した負対照をつけて収録する。
