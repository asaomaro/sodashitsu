# root一次照合メモ（上流工程への入力・未承認）

## 選定と出所

全体移行の残件T8.18.graph-tuiを、通常Linux端末でグラフを開き、状況と連携を見て設定し、同じ実行を操作して戻れる利用単位として扱う。固定基準の重み・タイトルを変更しない。Node拡張/Python合成/Vue維持、新規利用者向けで互換reader無し。既存のfull/autonomous・各task commit/push・noff main統合を継続。charter.md無し。

固定TS `/workspaces/sodashitsu-main-live-assistant-agents` のHEAD `176b20258b2082fa92b70abebc07e08e3023caef` をrootが直接読んだ。TSを変更しない。

- `packages/tui/src/modes/GraphView.ts:16` 以降。24×5のセルノード、選択・pan・client-local positions、タブタグ、node/background D&D、クリックの既存pane、3秒refreshとgeneration無効化、Escの段階解除、Tab/矢印、全体pause/resume、a/lのフォーム入口を実装。Webの位置には書かない。
- `packages/tui/src/modes/GraphDialog.ts:29` 以降。実際にはpane追加と線の追加/編集/削除フォームがある。graph rev、from/to/kind、trigger条件・本文・出力・busy、approvalのmode/lines、実行上限など。pane側は追加先tab・shell/利用可能engine・name・supervisor、作成済みpaneIDとstart済みを保持して二重作成を避ける。submitは205〜345行。Rust current APIの正確な欄・範囲はresearchで別途照合し、旧RPC aliasを導入しない。
- `packages/tui/src/modes/GraphTerminal.ts:40` 以降。既存paneのライブ窓は1つ。添付/購読/resizeを所有し、同じpaneの前ownerのdetach/unsub後に再開。閉じてもpaneを止めない。Alt+Escで閉じ、Ctrl+Enterで通常画面へ。同paneのkey/paste/mouse/scrollbackは既存VT部品を再利用し、lostで閉じる。
- `packages/tui/src/app/TuiApp.ts:1289` はGraphDialogを実際に結線している。
- `docs/agent-graph.md:534` 以降の端末説明は、描画・移動・設定・pane追加・既存paneの窓まで記載している。
- `docs/tui-parity.md:158 W30` は線の追加編集を提供しないと書いており、実物GraphDialog/TuiAppと上の現行利用説明より古い。W30だけを根拠に既存実装を落とさず、動いているコードを正とする。

rootの初回rg表示を限定したためGraphView不存在と誤推論したが、再照合で上記固定HEADの実在を確認した。別revisionだったとは扱わない。これは探索結果と実物の読解を分けるためのメモ。

## Rustの現在

通常TUIの `input.rs::Overlay` / `view/tab.rs` にgraph入口・画面は無い（graphicsは端末画像用）。serverの `runtime/ws/graph.rs` とsodactlのgraph_reads、既存Vueの連携UIがある。正確なAPI・認証/owner・上限はresearchでrootがcurrent sourceを照合する。汎用グラフ基盤を再発明せず、既存server/CLIのモデル・revision・通知・状態編集・通常TUIのVT/描画ACK/入力境界を再利用する。

## 受入の境界

Linuxローカル通常sodaを対象とし、読む・新しい線設定・pane追加・既存runの窓と通常画面への移動を一連で検証する。他OS・新規遠隔graph/fork/lineageの受入を同時に加算しない。実アカウント/稼働state/実資格/外部AIサービスは使わない。テストはprivate HOME/state/port/namespace/実PTY、実ブラウザーまたはクライアント自身の描画/WSを観測する。ソースfreeze後にrootだけ実行し、旧通常の実アサート失敗と同じ保存fixedpairの再確認、コミット済み外部worktree smoke、独立最終reviewまで行う。

## Rustアンカーの一次追補

- `crates/server/src/runtime/ws.rs:236` のgraph_read、links_get/update、fork_origins_get、settings/history/limit watchが現行の入口。旧TS `graph.get/update` をaliasとして復元しない。`runtime/ws/graph.rs:110` のstartはactorを拒否し、lease grantと1pending・取得2秒/保存8秒を所有する。Hub `panes/hub.rs:1886` がnormal grantを検査しgraph_observationを返す。公開前は既存queue_connectionで認証世代を検査。
- `panes/graph.rs` のObservationはworkspaces/tabs/panes。paneはkind、run_id、agent(Claude/Codex/Copilot)、subagentsを持つが、TSのagent作業フェーズは持たない。`web/src/agent-graph.ts` は閉じたshape/UUID/64paneを検査、`web/src/components/GraphPaneCard.vue` はrun_idから稼働/停止を表示。状態粒度を研究で明記し、存在しない詳細state APIを前提にしない。
- `crates/sodactl/src/graph_reads/wire.rs` はprojection/settings/link/historyの厳格なdecode・上限を既に持つ。private型をTUIへコピーするより共有化可能性を先に評価する。`crates/domain/src/graph_links.rs` のPatchはrevisionと有界operations、MAX_LINKS512、MAX_OPERATIONS64、MAX_PROMPT_BYTES8192、MAX_EXECUTIONS100。JSONのkind/欄は旧TSと違う。
- `crates/tui/src/view/tab/git.rs` はread-onlyoverlay、request ownerと取消、描画部品の既存例。mutable graph操作はDrop=abortだけをコピーせず、受理済み保存と結果不明を維持する。
- `input.rs::Action/Overlay` にgraphはない。mouseやVT/ACK/貼付のルーターは既存を使う。

追補：graph_linksのDocument内部Usageにusedはあるが、serialize_public_linksはusageを省き、現行CLI/Web Settings型もusedを持たない。実行回数をhistory件数から推測しない。researchで現在の正本から必要な公開観測を得る方法と既存consumerへの影響を評価する（新規要件の実装対象であり、既存APIに既にあると書かない）。

## T1候補のroot照合（実装中）

rootはT1の送出型・domain正本・TUI差分と新規graphモジュールを直接確認した。独立点検R1の初報は矢印方向の根拠が誤っていたため訂正を求め、最終の問題は左側宛先への区間がノードを横断して上書きされることと確認。別途、ノード内22セルにshortID8＋空白＋`Claude child:0`を描くと23セルとなりknownzeroの0が消えること、Appをterminal/stoppedと扱う表示を修正対象とした。独立指摘の件数には加算せずroot一次照合として作者へ依頼した。

`input.rs` Token::Extended は `ExtendedKey::allows_local_binding()` を local 引数に渡す。既存allowlistに新入口a・タグtがなくCSI-u等の拡張表現だけを使用すると新キーが無視されるため、新graph導線の最小許可と試験もT1作者へ依頼した。既存の他overlay全般を改修する範囲には広げない。

## T3に向けたrootの現行起動経路照合

T2作者が描画を実装している間にrootが `runtime/operator_requests.rs`、`operator_requests/records.rs`、`panes/operator_jobs.rs`、`domain/operations.rs`、`tasks/file.rs::InitialLaunch::interactive`、`runtime/caller.rs` を直接読んだ。

- `OperatorLaunch` はLocal/Machine/Resume/Desktopを持ち、Brokerの `launch_slots` と `launch_pool` はCAPACITY=2を共有。既存 `prepare` はengine用の必須InitialLaunchを返すため、新しいshell種別へ架空のengineを割り当てない。Graph variantで必要な段階を扱いつつ既存の容量・spawn/install/cleanupを利用する。
- `Hub::launch_operator_job` はspawnされたownerがexecute→job.finishを保持する。Reserveの保存はoneshotの受信側が閉じても待ち、startedのInstallが失敗した場合は未設置のhandleをstop/finishして回収し、判定不能ならUnknownとruntime faultにする。保存・子の回収前に枠を解放しない原則を維持する。
- `reserve_operator_pane` は現状workspace指定時にAddTabを計画する。Graphの追加はここをそのまま使って新tabを作らず、既存の選択tab/anchorへSplitPaneを計画する局所分岐が必要。
- `Edit::SplitPane` はlabelを持たず、新paneのlabel=Noneで計画する。名前も同じ保存へ入れるには、作成予定documentへRenamePaneの計画を合成してから一度だけ公開する等、既存の計画APIを利用できる。公開Editのwireへ既定値や互換フィールドを足す必要はない。
- `InitialLaunch::interactive` はClaude/Codexのprogram解決とDirectory::openを行いspawnしない。revalidateとverify_before_spawnでdirectory/programを再照合する。CallerGrantは物理WSと独立し、checkは通常sessionとruntime Running、owner_currentはidleを更新せず観測する。これを受付済みownerへ持たせ、物理WSのgrantだけへ寿命を結び付けない。

T3補足ガイドをSol mediumから受け取り、rootが `launch.rs:226`、`owner.rs:1056/1098`、`hub.rs:1354` を直読して再確認した。`prepare_io` は物理ConnectionGrantのcancellationを監視するため、受付済Graphにはその切断条件を流用しない。既存launch_pool/settledは共用しGraphのCallerGrantとruntime/段階期限へ局所適用する。`PreparedStart::activate_checked` はInitialLaunchをOptionで受けるためshellはNone、engineのみSomeでよく、generic executeの必須prepare前でGraphへ分岐できる。`Publication.published` と `saved.effect/unchanged_verified` で作成の確定・未適用・不明を判定し、単なるエラーを未作成と扱わない。これらはapproved contractを変えず、唯一のT3作者Terraへ実装ガイドとして渡した。

T3作者がstorage.rsへアンカー外探索1件を報告。rootはsave_graph_linksのwriter.lock_owned待ちとasync start_waiting、save_operator_domain→save_domain_with_policyを実物で確認した。Graph用held-loginはfuture生成ではなく同期の実pool.startを囲み、受付後はmonitor/settledを保持する必要がある。D8へ判断を記録し、rootの最終一次点検と関連試験へ引き継ぐ。

T3作者のアンカー外探索申告は4回（概算、同じ検索batchを1回とする）：storage既存実装の範囲読直し2回、graph_jobs/graph_lineage呼出検索1回、topology呼出範囲読1回。新規helper作成自体は探索に数えない。coding metricsはこの申告を根拠に集計し、rootの権威照合読解を重ねて数えない。

## T4前に追加確認するグラフの縦配置

rootがT3検証待ちにT1のport選択と実際の描画順を再照合。`graph.rs::connection_ports` はxの比較だけで左右を選び、source=(2,2)、destination=(2,10)、幅24/高さ5の通常縦配置ではlinkのports=(26,4)→(1,12)、中間x=13となりノード内部を横断する。ラベルを後から描くため、左右以外の配置で線が切り離される場合が残る。T1の既存試験は左右の最終cellであり縦ケースはない。T3実行中は製品を変えず、T3検証/コミット後・T4通常pairビルド前に局所的な上下port選択と、実ラベル後の最終cellの縦・逆縦・横方向重なりの試験を追加確認する。汎用ルーティング基盤は追加しない。T1点検は規定2ラウンド済みのため、この追加差分と判断はworkのcross/独立最終レビューへ引き継ぐ。

## T4準備中の追加一次照合

rootがgraph.rsのframe/mouseを直読。上部の `[p] [l] [a]` はmouse Downとキーから既存フォームへ到達するが、下部helpにT1時点の `p/l/a unavailable` が残っていた。T3の表示追補として同work内で修正し、通常幅の実セルと操作をT4で照合する。タスク点検上限を延長せず、D10のcross/最終独立reviewへ含める。

通常候補のbuildは全作者停止・source固定後に1回だけ既存release targetで実施する。既存Vueのgraph-local/links/revision試験は自身のDOMと物理WSを観測するため候補pairで再利用する。harnessの環境継承に対してrootでprivate HOME/XDGと資格なしの環境を明示する。旧通常pairの負対照setupは既存APIだけを使い、graphの他workspace実pane識別のassertionを失敗点とする。

## T4 engine部分成功の一次照合

operator_jobs.rs::graph_execute は graph.prepare をreserve前と実activate前に呼ぶ。従って候補取得後にengineファイルを削除する方法は作成前preflightで拒否され、開始部分成功の観測に使えない。tasks/file.rs::InitialLaunch::interactive/revalidateは実行ファイルpathとproject directoryを照合するがshebang interpreterを実行しない。rootはこの実sourceを直読し、privateな未作成interpreterのshebangを持つ実行可能engine fixture→作成後のexec失敗→private interpreterの作成→同じpaneでの明示Continueという試験方針を確認した。生のengine markerは既存smoke_operator_launch.py::ENGINEを再利用する。

T4完了時の未計画探索: 元T3で作者報告4件、transport作者のgraph.rs文言検索1件、state/entry作者の追加0件で計5件。root一次資料照合を二重計上しない。T4はtest/doc/入口のみのため計画通りtaskcheckを新設せずcross/独立最終reviewに含める。source固定と実行の全責任はrootが担当し、全実行前に作者を停止した。
