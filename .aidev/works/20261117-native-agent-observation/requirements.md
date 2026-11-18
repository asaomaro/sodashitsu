# 要件: 実行中エージェントの識別と状態観測

## 背景 / 課題
上位20261115-native-sodashitsu T7のoperator/task.prompt/desktop routingとT8のagent連携には、実際の担当をpane/run/プロセス世代へ結び付け、現在の状態と鮮度を確認するproducerが必要。共通PJファイルと規約・スキル参照は親受入済み（後者0ca7fbf）。Rust側は現在、拡張の新規task起動とnative PTYのrun/statusを持つが、担当agentの識別・観測serviceは無い（runtimeのagent/operator module不在とextension-tasks.mdの対象外を確認）。charterは無い。

固定参照の機能調査ではextensions/TaskAgentLauncher.ts、agent/AgentMonitor.ts、docs/plugin-agents.mdが対応する。操作元は別PCの明示起動・担当世代/アプリ/PJ固定を要し、追加入力はidle時にだけ送り、不明な送信を自動再送しない。これらは次のrouting/controlの課題であり、観測無しにidleや起動可能を捏造して進めない。旧Nodeのwire/保存/定周期pollの再現を合格条件にしない。

## 目的 / ゴール
利用者と後続の連携サービスが、Rustサーバの所有する現在の実PTYにいる担当の種類・実体・状態・鮮度を区別して確認できる状態。古いpane/run/PID世代や別の前面ジョブを現在の担当と取り違えず、不明・失効・観測失敗をready/idleへ変換しない状態。背景の観測が端末操作と終了を妨げず、常時のCPU/メモリ使用を有限に保つ。

## ユーザーストーリー
- US1: 利用者として、現在のワークスペース/paneでどの担当が動き、作業中・入力待ち・承認待ち・不明のどれかを確認したい。なぜなら、対話先を選ぶ際に過去の表示や別プロセスへ指示しないため。（AC1, AC2, AC3, AC5, AC6, AC-I1〜I5）
- US2: エージェント連携の開発者として、実プロセス世代と現在の観測に結び付くAPIを使いたい。なぜなら、task.prompt/operator/desktop制御へ進む前に、観測と実行権限を分離できるため。（AC1, AC2, AC3, AC4, AC5, AC7）
- US3: 管理者として、多数paneや遅いプロセス照合でも観測の資源と終了待ちを制御したい。なぜなら、軽量な実行基盤を維持し、観測待ちや切断で稼働端末を壊さないため。（AC2, AC4, AC7）

## スコープ
### 対象
- Rustサーバが所有する実PTY/runと現在の前面プロセスを起点にした担当の識別・世代管理・状態観測。
- 種類・状態の根拠/鮮度・未確認/失効を区別する有限のcurrent APIと、現在paneから確認する最小Vue導線。
- 現行task起動が持つ種類情報と手動起動の前面観測を調べ、安全に実体へ結び付ける。対応CLI/判定ソース/状態/推定の線引きはresearch/designで確定する。少なくともClaude/Codexの実用的な正の状態判定と、不明・別プログラム・不正/古い根拠の負の判定を扱う。
- 無制限な画面/history cloneやプロセス走査を避ける有限の観測、current性・取消・終了所有、private実PTY/fixture/current API/served browser/恒久smoke。

### 対象外（上位へ残す）
- 追加入力/task.prompt、別PC operator起動/claim/remote work/MCP、desktopへの操作要求、任意exec。観測値から実行権限を発行しない。存在しないproviderやcapabilityを告知しない。
- hookの実ユーザー設定への自動導入、実アカウント/モデルのログインやネットワーク利用、実HOMEのCLI会話/認証データの走査。必要なhook/recordの扱いはresearchで信頼と前提を確認し、採用する場合も明示的private fixtureで検証する。
- fork/resume、会話履歴/転送/要約、subagent/usage/cost/graph、Git/ask/schedules/machine/remote preview/remote desktop、全CLI/TUI/native desktop/残Vue。
- 旧Node保存/認証/wire/判定quirk/初回引継ぎと本体converter。他OS正式受入・正式資源比較・全Rust化の完了判定。

## 機能要件
- 問い合わせ側が任意のhost PID/パス/argvを指定して観測を広げない。現在のactual認証、workspace/pane/runとサーバの所有実体から対象を決める。明示PJが必要な操作では未設定をcwdで代用しない。
- PIDだけを永続IDにせず、実プロセスの世代と前面交代・runの停止/再起動・pane/workspaceの削除を照合する。agent等の実体IDは非nil canonical UUID、短いPIDや以前のIDを再利用しない。Sodashitsu通常再起動で未知の外部プロセスへ再接続しない。
- CLI種類の一致、OS起動ack、画面からの状態推定、実reportの有無、モデルの準備/完了を混同しない。対応したCLIの正の観測と反例を明示し、根拠不足・古い結果・未対応はunknown/stale等として示す。観測だけで入力/承認/起動を許可しない。
- 最新のrun/プロセス世代/対象だけへ結果を採用する。別paneの更新や古い照合結果で現在の状態・選択・focusを戻さない。失敗時も実例外、自由なargv、token、画面全文や会話をAPI/logへ漏らさない。
- 観測の件数/byte/画面範囲/履歴/頻度/同時処理/待機/期限を有限にし、空/非稼働/不明の対象へ高頻度の処理を積まない。観測リクエストでprocessを起動・入力・停止しない。
- 更新と失効を利用者が確認でき、切断・logout・対象変更・停止/故障で閉鎖する。受理済みの照合IOが実終結するまで所有し、observer取消を実完了と見なさない。既存PTY、拡張、保存とshutdownを壊さない。

## 非機能要件 / 制約
full/autonomous aidev。Rootが実装/一次source・依存の意味を確認し、重要なprotocol/状態/権限/実所有/必要unsafeにtaskcheck、全差分cross/fresh final/修正再review。docs/見た目/test-onlyはcrossへ。task local commit、途中push/PR無し、最後に履歴を維持する。数十fileとなる場合は要件段階から分割を検討する。

元repo/固定参照/稼働server/PTY/実state/実資格情報を変更しない。検証はprivate HOME/PATH/cwd/config/PJ/state/portと専用CLI/プロセスfixtureだけ。既存Nodeの機能調査はread-onlyで、build/install/runや互換比較の基盤を追加しない。NodeはJS拡張、Rustはbackend/desktop処理、Python音声・Vue維持の方針を変えない。

## 完了条件（受け入れ基準）
- [x] AC1: actual認証/所有PTY/current workspace/pane/runと実前面プロセスへ担当を結び付け、別runtime/callerや任意PID/path・古い世代の結果を拒否する。
- [x] AC2: private実PTY/子プロセスで前面交代・run停止/再起動・pane削除・世代ABAを検査し、担当の非再利用UUID/消失/新規担当と不明を区別する。通常再起動で旧PIDへ再接続しない。
- [x] AC3: Claude/Codexの正の状態と反例をactual fixture出力/実体で検証し、種類・状態・根拠/鮮度・unknown/staleを正しく返す。起動ackや推定を準備完了/入力許可/LLM完了と断定しない。
- [x] AC4: 件数/byte/観測範囲/頻度/同時照合/queue/期限が有限で、遅い照合・取消・切断・故障/stopでも実settlementとleaseを保持し、既存端末/保存/拡張と終了を壊さない。
- [x] AC5: strict current DTO/固定error/有界返答を提供し、secret/argv/自由例外/画面全文/会話を公開せず、旧形式readerや架空grant/capabilityを追加しない。
- [x] AC6: actual current APIとserved Vueから現在の担当/状態/鮮度/不明/失効を確認でき、別paneやlate結果へ誤表示せず通常の選択・端末入力・既存modal操作を保つ。
- [x] AC7: 重要guardのactual build/named failure/exact復元、関連回帰、taskcheck/cross/fresh final、committed独立target恒久smokeが通り、残機能/未検証OS/正式性能を引き継ぐ。

## 相互作用の受け入れ基準
- [x] AC-I1 開く/閉じる: 現在paneの担当情報へ明示操作で入り、閉じる/Escapeで戻る。対象無し/未判定も理由を示す。
- [x] AC-I2 選択/更新: 現在paneの切替と明示更新/受信更新を区別し、観測のためだけにprocess起動/指示/停止を送らない。失敗/失効時も自動制御へ変わらない。
- [x] AC-I3 キーボード: Tab/Enter/Escapeと通常コピー/IMEで情報確認から退出まで完結する。
- [x] AC-I4 フォーカス: 開く/閉じるで現在の起点へ移動し、観測完了や別pane更新/遅延で入力中のfocusを奪わない。
- [x] AC-I5 既存操作: modal上のキー/貼付/ホイールをPTYへ漏らさず、表示更新で端末widgetや入力先を不必要に作り直さない。

## 未確定事項 / researchで解消すること
既存Rust PTYの所有/前面照合/プロセス世代/Terminalの有限観測APIと終了lease、実CLIの種類と状態の根拠・official support/変更可能性、未判定/失効の表現、有限で軽い周期/イベント駆動、current API/最小Vueの結線。NodeのAgentMonitor定周期をそのまま採用せず、軽量性と安全なcurrent性の代替を比較する。利用者の製品方針判断が必要な事案は現時点でない。
