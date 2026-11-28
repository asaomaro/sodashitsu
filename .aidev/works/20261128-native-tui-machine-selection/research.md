# 調査 · 通常の端末版から接続先を選んで作業を続ける

対象は [requirements.md](requirements.md) の Linux 通常 TUI。現行 Rust のコードと、固定 TypeScript 版 `176b20258b2082fa92b70abebc07e08e3023caef` の実装を読んだ。以下は変更前の調査結果。実 SSH と実 PTY での動作は受け入れ検証で確かめる。

主担当も通常起動、Unix資格・認証、機器HTTP/WSとscope、同peerの再結合、固定TypeScriptの切替・機器一覧、および現行Webのrealm照合を直接読んで確認した。[直接照合](evidence/root-preflight.md) と [参照ファイルSHA](evidence/root-source-index.tool.json) を保存した。ローカル資格から実SSHまでの結合が成功済みという主張は含めない。

## 調査の問い

- Q1　通常 TUI の資格で機器一覧・scope・中継を使えるか。機器、実行主体、物理接続をどの値で照合できるか。
- Q2　通常 TUI の作業先確定、端末入力、画像描画と ACK、再接続は、どの接続と run に結び付いているか。
- Q3　現行の補助操作とクリップボードのうち、遠隔選択中に誤配送を防ぐ必要がある入口はどれか。
- Q4　一覧の開閉、選択、取消、画面外の行、フォーカスに使える既存の操作は何か。固定版で未選択機器への要約接続は何を担っていたか。

## 判明した事実

### 通常 TUI の資格から機器中継まで

- **F1**　通常起動は state dir を指定して A のローカルセッションを得て、A で `initial_tab` を解決し、`run_workspace_tab` に渡す。Linux の `LocalSocket` はカーネルの peer UID を確認し、instance UUID と state dir の device/inode を名乗る。A も UID と scope を照合し、`Operation::Http` を承認した Unix ストリームだけで private router を提供する。起動時に受け取る資格はメモリーにあり、発行用ストリームが lease として保持される。資格は認証世代と結び付き、接続の終了・失効で利用できなくなる。 `crates/server/src/bin/soda/launch.rs:197,268`、`crates/management-client/src/local_tui.rs:17`、`crates/server/src/runtime/bridge/local_tui.rs:29,149,178,205`。
- **F2**　private router は通常ルートを組み込むため、`GET /api/v1/machines`、`POST /api/v1/machines/open`、機器中継は同じ Unix HTTP から到達できる。機器 API の `authenticate` は bridge actor を拒み、通常の cookie から `CallerGrant` を作る。認証状態の `verify_session` と owner の確認には local terminal session が含まれる。このコード経路は既存資格を A の機器操作に使えることを示す。local terminal lease→機器 API→実 SSH の組合せは実動作で確認する。 `crates/server/src/runtime/http.rs:106,984,1010`、`runtime/http/machines.rs:50`、`crates/server/src/runtime/caller.rs`、`crates/server/src/auth/state.rs:202,267`。
- **F3**　一覧には A の `runtime_id` と `revision`、登録機器 UUID、label、enabled、status、profile 世代、online の peer instance と物理 `connection_id` がある。SSH target、遠隔 state dir もレスポンスに含む。サーバー出力上限は 128 KiB、登録上限は 32 件。open は machine UUID と expected generation を受け、online の link を確認し、A の runtime、machine/profile/peer、scope、物理 connection、capabilities を返す。読み取り中の一覧変更は conflict になり得る。CLI と Web はどちらも open の返答を選択元の一覧の行と突き合わせる。 `crates/server/src/runtime/machines/metadata.rs:24,29,45`、`crates/machines/src/limits.rs:2`、`crates/server/src/runtime/http/machines.rs:128`、`crates/sodactl/src/machines.rs:219,295,368`、`web/src/machine-client.ts:79`、`web/src/machine-model.ts:168`。
- **F4**　画面 WS は A の `/api/v1/machine-channels/{scope}/ws/{connection}` を `soda.v1` で開く。中継 HTTP は A の `/api/v1/machine-channels/{scope}/api/v1/…` と `soda-machine-connection-id` を使う。両方で A の資格と `pin_current` による現行物理接続の照合がある。転送先は固定の origin-form allowlist。HTTP 側は転送リクエストを作り直し、元 cookie を引き継がない。scope は caller、profile 世代、peer に結び付き、同じ peer に物理再接続するときだけ既存 scope の再結合が可能。peer が交代した scope は無効になる。 `crates/server/src/runtime/http/machines/relay.rs:15,68,86,108,271,332`、`crates/server/src/runtime/machines/mod.rs:27`、`runtime/machines/scope.rs:176,374,545,555`、`runtime/bridge/dispatch.rs:36,203`。
- **F5**　Web の現行実装は操作中の B とは別に A の機器 overview を得る。復旧時は A の runtime、machine、generation、peer を確認し、open 応答と最新行を再照合する。さらに `MachineTransport.rebind` は scope UUID を含む同一 realm を要求し、旧 binding の HTTP と WS を閉じる。B の `welcome.connection_id` は画面アプリ内 WS の ID で、上の A→B 物理接続 ID とは用途が異なる。 `web/src/App.vue:223,264,275,340`、`web/src/machine-scope.ts:48,105,117,135,154`、`crates/tui/src/connection/tab.rs:376,1183`。

### 選択、描画、入力、復旧

- **F6**　`Endpoint` は `Copy` の Loopback、外側端末の画像有効フラグ、Linux の任意の `LocalSocket` を持つ。TCP はループバック限定。Unix の場合も Host と Origin は A のループバックを使い、`Loopback::upgrade` のルートは `/api/v1/ws` 固定。現在の HTTP helper は Unix/TCP の選択と cookie の共通化を担い、機器 scope を持たない。 `crates/tui/src/connection.rs:95,113,141,149,462,468`、`crates/management-client/src/loopback.rs:31,61,78`。
- **F7**　`open_tab` は WS の welcome と `state_read` から選択可能な構造を読み、各 terminal pane の run を別の GET `/api/v1/panes/{pane}/status` で確認する。status は表示対象の pane、稼働状態、run UUID、PID を検査する。既存の中継はこの GET を許可する。WS だけを遠隔化して HTTP を A に残すと、A/B が同じ UUID の場合に誤った run 情報で候補を作れる。タブの構成は `TabSelection`、ローカルの作業先候補は `navigation::workspace_choices` に既存の規則がある。exact tab の取得と workspace 遷移では初期フォーカスと稼働 run 必須の規則に差がある。 `crates/tui/src/connection/tab.rs:55,292,351,376,393,440`、`crates/tui/src/connection.rs:432`、`crates/tui/src/navigation.rs:51`、`crates/server/src/runtime/bridge/dispatch.rs:67,90`。
- **F8**　外側端末を初期化して得た画像能力が `with_inline_images` から `pane_subscribe` に渡る。frame は購読中の pane/run に結び付き、初回は state で現在のタブ構成を再確認する。Viewer はフレーム末尾の TTY 書き込みを待ってから ACK し、能動 pane で同じ sequence が描画・ACK されたことを確認して入力を解禁する。入力は対象 run と request を照合し、保留を有界にする。 `crates/tui/src/view.rs:208`、`crates/tui/src/connection/tab.rs:926,980,1085,1127,1165`、`crates/tui/src/view/tab.rs:1824,1903,1951,2588`、`crates/tui/src/interactive.rs:124,297`。中継の inline PNG には既存試験がある。 `crates/server/src/runtime/bridge/service_tests/inline_png.rs`、`web/tests/machine-terminal-inline-images.spec.ts`、`web/tests/machine-terminal-sixel-images.spec.ts`。
- **F9**　既存のローカル復旧は、落ち着いた状態の transport error だけで最大 12 秒、同じ tab を開き直す。旧タブと交換候補の構成と全 pane/run 対を `verify_reconnected` で照合するが、machine/realm は持たない。置換後に projection と ACK を作り直す。run 終了・失敗のフレームは現状では Viewer を退出させる経路を持つ。切断した遠隔画面で元の選択や終了を続ける状態は現状にない。 `crates/tui/src/view.rs:32`、`crates/tui/src/view/tab.rs:423,458,498,841`、`crates/tui/src/connection/tab.rs:668`。
- **F10**　`suspend_for_switch` は clipboard job を取消し、Interactive の pending/queue/modes を捨て、外側画像を片付ける。`display_tab` は pane projection を作り直し queued event を捨てるが、既存の waiting/question 設定を継承できる処理であり、ローカル選択では `save_tab_focus` を描画後に呼ぶ。機器間でこの継承を無条件に使うと前の機器の状態が残る。 `crates/tui/src/view/tab.rs:1125,1798,2413`、`crates/tui/src/interactive.rs:106,116,124`。

### 遠隔選択中に影響する入口

| 入口 | 現行の経路と境界 |
| --- | --- |
| 通常キー、確定 UTF-8、文字貼付け | `Interactive` が `Job::Keys/Paste` にし、能動 pane/run の `TabConnection::input` を使う。bracketed paste は外側で一連の入力として扱う。 `crates/tui/src/input.rs:143`、`interactive.rs:153,273`、`view/tab.rs:1882,1918`。 |
| Ctrl+V の画像貼付け | `Action::Clipboard` は通常の文字貼付けと別の `Job::Clipboard`。画像取得・A の pane/run/WS を指定した HTTP upload・返信の絶対パスを pane 入力へ変換、の順。画像が得られなければ従来の Ctrl+V を送る。現状の結果照合は `Target`（pane/run）のみ。A の `clipboard-image` POST は橋の HTTP allowlist にない。Web の遠隔画像貼付けは別の WS chunk プロトコルを持つ。 `crates/tui/src/input.rs:543`、`view.rs:635`、`interactive.rs:341`、`view/tab.rs:1882,1928`、`connection/clipboard.rs:16,39,60,128`、`crates/server/src/runtime/bridge/dispatch.rs:36`、`runtime/machines/proxy/websocket.rs:619`。 |
| startup、選択の保存、ズーム、分割 | `initial_tab/save_tab_focus/toggle_tab_zoom/split_tab` は private local route。`focus_after_draw` も同じ書込みを呼ぶ。既存の pane 循環と方向フォーカスは Viewer 内の選択と再描画なので性質が異なる。 `crates/tui/src/connection.rs:162,193,210,227,253,279`、`view/tab.rs:1093,1141,1747,2413`、`crates/server/src/runtime/http.rs:984`。 |
| 基本の pane 接続、タブ/ワークスペース | `connect/connect_in_tab/connect_neighbor` は別の pane viewer にも使う公開 helper。`connect_tab` は対象 tab から購読を作る。`move_tab/enter_workspace/workspace_choices` は今の `local` 存在チェックに依存し、機器の識別はしない。`open_waiting_notice/connect_fork_child` も同様。`read_tab_state` と `current_run` は共通の低層。 `crates/tui/src/connection.rs:299,303,322,341,353,432`、`connection/tab.rs:292,302,315,328,339,351,376`。 |
| 通知、質問 | `TabConnection` が通知購読・判断と質問購読・返答を WS で扱う。通常 workspace タブは観測を有効にする。`open_waiting_notice` と描画後の private focus 保存も使う。機器中継に質問 capability があることと、TUI の補助画面を B で安全に提供できることは別の確認になる。 `crates/tui/src/view.rs:258`、`view/tab.rs:1269,1492,1567`、`connection/tab.rs:328,527,591,955,968`、`crates/server/src/runtime/machines/proxy/websocket.rs:44`。 |
| Git、履歴、fork、予約 | Git は `git_project`、`current_git_run/verify_git_run` と HTTP 読み取りを行う。HTTP 中継に Git capability と別の admission があり、通常 TUI の Git viewer は別セッション確認も使う。履歴の list/resume/verify、fork/worktree preview/start/status/notice、予約の接続・読み書き・graph はそれぞれ補助接続を開く。機器切替時はそれらの既存レスポンスやバックグラウンド操作を B の作業に属するものとして扱えない。 `crates/tui/src/connection/tab.rs:284,339`、`connection/git.rs:121,158,170,225`、`connection/history.rs:17,38,49,62`、`connection/fork.rs:23,37,51,67,96,120,135`、`connection/schedules.rs:181,348,376,393`、`crates/server/src/runtime/http/machines/relay.rs:86`。 |

### 操作の比較

| 実装 | 開く・動く・確定・取消・フォーカス |
| --- | --- |
| Rust のワークスペース | Ctrl+B → u で開く。番号で 1 行を即選択、Esc・時間切れ・リサイズで取消。入力を止め、描画後の `pending_input` を除外し、背後の WS も監視する。行は画面高で切る。取消後は再描画して元の run が準備済みなら入力を戻す。 `crates/tui/src/input.rs:425,536`、`view/tab.rs:1597,1681`、`screen.rs:84`。 |
| Rust の履歴 | Ctrl+B → H で開き、上下で移動、Space で再開、Esc で取消。表示範囲はカーソルを追い、一覧用キーが背後の pane に流れない。`HistoryView::frame` は文字幅と制御文字も処理する。 `crates/tui/src/input.rs:456`、`interactive.rs:569`、`view/tab/history.rs:46,76,111`。 |
| 固定 TS の機器付きワークスペース | navigate に入ると、現在機器と他機器の workspace をサイドバー順に上下移動する。Enter で対象機器と workspace へ移り、Esc の取消は選択カーソルを消す。remote key は machine/workspace の組。切替時は terminal モードに戻り、通知、ask、画像貼付け、ダイアログ・メニュー、表示ビュー、予約、履歴画面、graph、model、pane をリセットしてから WS を retarget する。選択不可は toast。 `/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/actions/TuiDispatcher.ts:1097,1118,1245`、`app/TuiApp.ts:1551`。 |

固定 TS の `MachineWiring` は手元から来た機器一覧だけを採用する。未選択機器ごとに一つの軽量接続があるのは、一覧で機器を選ぶ前からサイドバーに他機器の workspace 要約を出すため。遠隔表示中に手元の一覧、共有設定、ペアリング通知を受ける軽量接続にもなる。今回は機器を選んでからその作業先を読む要件であり、全機器の workspace を常時プレビューする必要はない。Rust には手元の機器一覧、選択した scope の state、Web の手元 monitor という現行の参照経路がある。 `/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/net/MachineWiring.ts:42,52,61,79`、`web/src/App.vue:223,275`。

## 影響範囲と実装アンカー

| 起点 | 担当する境界 |
| --- | --- |
| `crates/management-client/src/local_tui.rs:17`、`loopback.rs:61,78`、`crates/sodactl/src/machines.rs:295,368,408` | A の認証済み Unix ストリーム、WebSocket upgrade、既存の Rust 側一覧・scope 検証と HTTP ルートの参照。 |
| `crates/tui/src/connection.rs:95,141,432,462`、`connection/tab.rs:376,393,668` | 画面 WS と HTTP status の結線、作業先解決、同じ run の確認。 |
| `crates/tui/src/input.rs:425,526`、`interactive.rs:106,153`、`view/tab.rs:253,363,498,1597,1798,1824` | 起動キーと一覧への入力所有、取消、切断時の操作、画面の選択・復帰、描画後の解禁。 |
| `crates/tui/src/view/tab.rs:993,1125,1882,1928,1951,2413`、`connection/clipboard.rs:39` | 接続先の表示、画像と補助操作、機器間切替後に適用できる状態の確認。 |
| `crates/server/src/runtime/bridge/local_tui/tests.rs:504,560,619`、`runtime/machines/scope/tests.rs`、`crates/tui/examples/workspace_tab_smoke.rs` | 既存の private lease/失効、scope の隔離、通常タブのテスト参照。隔離 SSH の既存参考は `scripts/smoke_machine_ssh.py:537,679,689`（OpenSSH クライアントと Paramiko peer）。通常起動から実 SSH A/B を通す受け入れ fixture は本調査では未実行。 |

## 実現性とリスク

- 既存の Unix 資格、A の機器 API、scope 中継、タブ projection をつなげる経路がある。remote scope のための新しいサーバーサービスが必要という根拠は見つかっていない。A の資格は A との通信に限定し、B 用の別資格を端末側に持ち込まず既存の中継が管理する。
- 自動復旧では機器の照合と run の照合を両方満たす必要がある。Web と同じ realm の照合に加えて、TUI の pane/run 比較を適用する。物理 connection ID と画面 WS の ID は更新され得る。A の runtime、profile 世代、peer、scope の変更や、同じ realm での run だけの変更は再選択を要する。旧入力の結果が不明なら再送せず、旧 ACK、画像、aux 作業の結果を交換候補へ引き継がない。
- 既存の読み書きは選択可能な最新状態を検査するが、今の transport error・stale tab や run の終了は TUI を終える経路になる。B の選択後はエラーから戻る操作をローカル入力として提供する必要がある。入力準備がない時点から既存の `tab_action_allowed` をそのまま使うと一覧を開けない。
- 一覧や接続待ちからの Esc による取消は既存の workspace picker の一部だけでは満たせない。`Signals::guard` が operation と並行して外側入力を読むことと、入力側でその時点の Esc を overlay として認識することを分けて確かめる。遅れて成功した候補は取消後に画面へ適用できない。 `crates/tui/src/view/tab.rs:363,1597`、`crates/tui/src/interactive.rs:106,153`。
- 補助操作は remote で利用不可と表示して、A に触れる helper の起動前に止める。特に clipboard job を A で開始して B の同 UUID にパスを入力する経路を閉じる。既存の文字貼付けは独立した経路で維持できる。remote label と作業先名は TTY に載せるため表示幅・制御文字を扱い、SSH target や絶対 state dir は候補名に含めない。
- 既存の開通期限 10 秒、再接続 12 秒、tab 購読 64 件、overlay event キュー 512 件と byte 上限、local Unix 接続・lease 各 16 件がある。追加の一覧問い合わせ、再試行、作業先探索がこれらと競合しないことを確認する。 `crates/tui/src/connection.rs:50`、`view.rs:32`、`connection/tab.rs:36`、`view/tab.rs:57`、`crates/server/src/runtime/bridge/local_tui.rs:26,103`。

## design への申し送り

### 主担当の既存製品による到達確認

実入力の補足: `panes/hub.rs::prepare_run`（1220）と `start_terminal`（1455）、`domain/src/lib.rs::new_id`（42）を主担当が直接確認した。runはOS乱数から新規生成され、現行の保存snapshotから同じrunを注入する経路は無い。実SSHでは保存pane UUIDの重複を使い、完全なTargetの重複は接続層/Viewer fixtureで補う。製品のUUIDフックは設けない（D4）。

設計中に主担当が保存済みの正例 v5 を使い、専用一時状態の実サーバー A と private Unix ソケットで UID を検証し、IssueSession の lease を保持して別 HTTP ストリームから機器一覧を取得した。HTTP200、117 bytes、runtime/revision の UUID と空の machines 配列を確認した。製品ソースや Cargo の変更・新規 build は無い。これで F2 の Unix資格→機器一覧の組合せは実測できたが、scope open と実SSH/Bの結合は未検証のまま。[検証用プローブ](evidence/private-catalog-probe.py) [実際の終了と出力](evidence/private-catalog-probe-start.tool.json)

- AC-I1〜I5 は、既存の prefix と overlay の所有・復帰を使い、上下・Enter・Esc と現在行に追従する表示を採ると整理しやすい。番号による即選択と画面高による候補切捨ては今回の相互作用と合わない。機器の起動キーは現行 chord 表と照合して決める。`m` は現行 TUI の該当 match に割り当てが見つからなかった候補。文言、狭い画面、再接続中の選択と終了、段ごとの Esc の挙動は design で確定する。
- A を選択元と戻り先として保持し、B の選択は machine/scope、物理接続、作業先、描画済み run の順で検査できる。B が変わったときに A の稼働 run へ安全に戻せる記録の持ち方、B の候補取得時点と確定時点の run 照合、失効時の unknown 表示は design で詰める。ローカルの初回タブ作成・設定保存と、B で既存作業先を見る操作のサーバー書込みは区別する。
- 実装分解の候補は、一つの work 内で「資格と中継経路」「端末選択と入力・画像の所有」「隔離 fixture での結合と操作文書」。既存の機器登録や閲覧者向け認証を別機能として増やす必要は見つかっていない。
- 残る実測・確認は、private Unix から scope open と WS/GET を通す実経路、同一 realm の物理再接続と同一 realm の run 交代を独立に観測できる fixture、端末の画像モードと描画の可視化、待機中に Ctrl+B／Esc を受けた時点と応答喪失時の扱い。B を選んでいる間の A の同一 run 復帰と、補助操作の A 側副作用が発生しないことも確認対象。
