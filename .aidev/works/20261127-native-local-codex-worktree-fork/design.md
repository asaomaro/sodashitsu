# 設計 · LinuxでCodexの会話を新しいworktreeへ分岐する

## 概要と方針

[要件](requirements.md)のCodex worktree分岐を、現行のGit確認・作成、子の通常シェル、起動監視と通知に結線する。通知を選んだCodexだけに、起動に使った元UUIDと異なる子の会話報告を条件として加える。設定や公開APIに旧版の形式を追加しない。対象は分岐の管理WebSocketとPTY所有、共有管理クライアント、CLI、Vueと端末版。

## 依拠する既存の事実

- R1。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` は、Gitが作った新workspaceで `codex fork ID --cd DIR` を起動する。Codexの通知は安定した待機に加えて、元と異なる会話IDの報告を待つ。 [利用手順](/workspaces/sodashitsu-main-live-assistant-agents/docs/agent-fork.md#codexgithub-copilot-cli) [起動と事前再照合](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/agent/AgentForkRunner.ts#L273) [通知直前の待機判定](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/agent/AgentForkRunner.ts#L440) [固定引数](/workspaces/sodashitsu-main-live-assistant-agents/packages/server/src/agent/agentFork.ts#L30)
- R2。Rustの `Current::preview_id` はCodexの報告世代と作業場所の物理情報を含む。worktreeの確認は現在Codexを拒否し、利用可能な応答には報告世代のIDを入れる。端末版は同じ場所の確認IDとの一致を候補と確定の両方で確認する。Gitの `checkout_revision` は既存の作成経路が照合する。 [Git作成直前の照合](../../../crates/server/src/runtime/git_history/checkout.rs#L100) [確認と起動](../../../crates/server/src/runtime/ws/agent_fork.rs#L266) [端末版の照合](../../../crates/tui/src/view/tab/agent_fork/worktree.rs#L101)
- R3。既存 `ForkSource` は実checkout pathとdevice・inodeを子シェルの作成に使う。起動入力を全量確認したときに限り、準備監視と分岐元注記が始まる。Codex用の引用、実行ファイルの解決、入力長検査は同じ場所への分岐で確立した。 [子のパスとガード](../../../crates/server/src/runtime/panes/fork_child.rs#L92) [書込みと注記](../../../crates/server/src/runtime/ws/agent_fork.rs#L760) [固定コマンド](../../../crates/server/src/runtime/ws/agent_fork.rs#L812)
- R4。Hubの `BindingScope` は現行runの報告世代と、フックの物理祖先から確保した `ReportOrigin` を持つ。報告元の交代で古い世代を失効させる。fork監視が入力証明に使う `PinnedActor` は前面・プロセスの実行ファイルと有効期限を持つ。現在の通知経路はClaude専用だが、`editable_composer` はCodexにも対応する。 [報告の所有](../../../crates/server/src/runtime/panes/work_binding.rs#L111) [物理祖先](../../../crates/server/src/runtime/pane_invocation.rs#L69) [報告の失効](../../../crates/server/src/runtime/panes/hub.rs#L2135) [PTYの入力証明](../../../crates/server/src/runtime/panes/owner/observation.rs#L215) [入力欄の判定](../../../crates/agent-observation/src/detect.rs#L110)
- R5。通知には既存の開始接続、子run、手動入力世代、二段のPTY書込み、各段の出力監視、結果照会がある。Vueのworktree選択と端末版の `W` は現在Claudeに限る。CLIにはすでに通常のworktree確認と通知照会の経路がある。 [監視と照会](../../../crates/server/src/runtime/ws/agent_fork/readiness.rs#L381) [物理書込み](../../../crates/server/src/runtime/panes/owner.rs#L1644) [Vue](../../../web/src/components/WorkspaceSession.vue#L137) [端末版](../../../crates/tui/src/view/tab/agent_fork.rs#L233) [CLI](../../../crates/sodactl/src/agent_fork/flow.rs#L85)

## インターフェースとチェック順

### Gitから子シェルまで

1. `agent_fork_preview` と `agent_fork_worktree_preview` は同じ `Current::preview_id` で両エンジンの元会話を束縛する。worktreeでは現在の物理cwdでGitを調べ、従来どおり `checkout_revision` と候補を返す。利用可能・不可の応答形と、現在の会話の種類を示す既存の同じ場所の応答を再利用する。
2. `agent_fork_worktree_start` は元の前面・報告・場所、接続資格、確認IDとGitの確認を照合し、既存の予約とcheckout処理を通す。予約からGitの副作用までは、`fork_checkout` の `same_origin` が作成先の準備前と各Gitコマンドの開始前に元の物理cwdを再取得し、元のディレクトリとパスの一致を検証する。同じ箇所の `ForkSource::with_current` は開始資格、元報告世代、元の前面、取消と期限を確認する。`checkout::create` は確認改訂とGitの基準を照合してから登録と展開に進む。Gitの書込み後は実際に確定したworktreeのルートを子のcwdと `--cd` に使う。作成済み・作成未確認のパスと操作IDは既存応答を通す。 [通常管理の予約](../../../crates/server/src/runtime/ws/history.rs#L164) [Git開始境界](../../../crates/server/src/runtime/git_history/broker.rs#L366) [開始資格と元の前面](../../../crates/server/src/runtime/panes/fork_child.rs#L133)
3. 通常シェルの準備後に `launch_child` が元の報告・物理プロセス・物理cwdと確認IDを再照合する。起動入力の `ForkWrite::prepare` で元の物理cwdと子シェルのcwdを調べ、`ForkWrite::with_current` は物理書込みで開始資格、元報告世代と元の前面、子runと子の通常シェル、取消、期限を確認する。Codexの既存の単一引数への引用と長さの検査を適用する。開始前の取消、未書込み、書込み結果不明の区別を維持する。Gitの作成が確定していれば子の起動を確認できない場合も作成済みパスを返し、自動再送は0回とする。 [子シェル待ち後の再照合](../../../crates/server/src/runtime/ws/agent_fork.rs#L712) [物理cwdと起動境界](../../../crates/server/src/runtime/panes/fork_child.rs#L183)起動入力の全量受理を確認した場合だけ、分岐元注記と準備監視を始める。

### 子の報告と最初の知らせ

1. `first_notice` は既存の真偽値と初期値を使う。通知文を作る入力は、確定済みcheckoutの元ルートと新ルート。既存のパス検査を通す。Codexで送る予定のとき、実際に起動引数に使った元UUIDを監視の内部に渡し、操作ID・子workspace・pane・run・開始接続に束縛する。
2. 既存の `ForkReader` で子の現行前面Codexを観測し、期待する種類の `PinnedActor` を得る。同じ子の `BindingScope` をHubから取得し、現行Codexの報告UUIDが有効で元UUIDと異なり、`ReportOrigin` がそのrunの前面にいることを確認する。PTYの `ProcessImage` と報告元の `ProcessObservation` を、`ProcessObservation::same_process` と同じプロセス識別・開始情報で照合する。比較はPTYの型に閉じた方法を追加し、数値PIDやグループだけを証拠にしない。 [既存のプロセス比較](../../../crates/pty/src/linux/observation.rs#L409)
3. `ScreenIdle`、`editable_composer(Kind::Codex)`、同一の現行報告と物理プロセスが既存の待機判定を満たした場合だけ通知用証明を一回消費する。`editable_composer` は本文の入った入力欄も認識するため、本文前は必ず `ScreenIdle` と併用する。空の証拠は `detect` の `codex_prompt` が照合するカーソルの列位置（0始まりで2）、空のプロンプト記号または薄く描画されたプレースホルダー、所定のフッターで、本文の物理書込み前にもこの条件を確認する。未報告・元UUID・承認画面は期限まで待機する。先行する手動入力、観測の交代、切断や失効は既存の取消条件を使う。観測中の手動入力世代が変われば既存の安定判定をやり直す。Claudeの証明と準備監視は現行の条件を保つ。Codexで通知を選択した場合は、Claudeの既存の通知選択時と同様に、起動の準備状態も通知に必要な証明を待ってから `Ready` になる。Codexでは新UUIDの報告と安定した空の入力欄の両方が必要になる。通知未選択時は既存の準備判定を用いる。
4. PTY所有者が既存の本文・Enterの分割書込みを行う。各物理段階は、開始接続資格、子run、手動入力世代、時限、`PinnedActor` の現在性、子報告世代と物理一致を検査する。既存の接続・runのガード内に報告世代の検査を加え、同じガードを再取得しない。Enterの境界は、本文が入った状態で現在の前面と `editable_composer` を既存の `guard_split_output` と画面再確認で照合する。本文前の空欄条件は再び要求せず、承認などで編集可能な入力欄を失えばEnterを止める。実行ファイルの確認、通常入力の取消、前面の変更による停止も既存の経路を使う。 [報告世代の保護](../../../crates/server/src/runtime/panes/work_binding.rs#L141) [空欄を認識するCodexの画面判定](../../../crates/agent-observation/src/detect.rs#L193) [入力済みでも成立する編集可能判定の試験](../../../crates/agent-observation/src/detect/tests.rs#L522) [本文前の画面検査](../../../crates/server/src/runtime/panes/owner.rs#L1574) [Enter前の出力の再確認](../../../crates/server/src/runtime/panes/owner.rs#L1481) [書込みの認可](../../../crates/server/src/runtime/panes/owner.rs#L235)

## 終了状態と利用者の入口

- `agent_fork_status` と `agent_fork_notice_status` を既存の操作ID・子の組で照会する。利用者が通知を選ばなければ `off`、選んで判定中は `waiting`。通知の書込み着手は一回だけ `Waiting → Sending` に進める。本文とEnterの両段の全量受理が確認できた場合は `sent`、全体で0バイトと確定した場合は理由付き `skipped`、一部の書込みを確認できて未完了と確定した場合は `partial` とする。どちらかの段で物理的な受領結果が確認できなければ、他方の書込みが確認できていても `outcome_unknown` とする。終端状態から送信処理に戻らない。開始接続の失効で書込みを止め、有効な再接続からの結果の参照は従来どおり許す。既存の保持期間と同時実行枠、検出30秒と検出後の通知期限600秒を使う。再観測で通知期限を延ばさず、照会や接続の再確立から送信を起こさない。会話UUIDや通知本文を照会に追加しない。 [状態と文面](../../../crates/server/src/runtime/ws/agent_fork/notice.rs#L6)
- Vueと端末版は利用可能なCodexにも既存のworktree選択を表示する。CLIは `--worktree` と `--first-notice` を既存どおり使う。既存のGit候補・競合・作成パス、通知の初期オフ、開始前の取消、結果と子への移動、フォーカス復帰を共用する。

## 受け入れ基準との対応

- AC1: 通常管理の現在ペインから元の会話と物理cwdを取得し、実Gitの確定パスを子のcwdと固定引数で照合する。T1、T4。
- AC2: 確認応答から二つの確認IDを受け、予約後かつGit開始前と、子シェル準備後かつ起動入力前の両方で、開始資格・元の前面・元の物理cwdの変化を観測する。Git作成後の起動失敗・書込み受領喪失では、作成済みパスの返却と自動再送0回を確認する。T1、T4。
- AC3: 利用者が選んだ `first_notice`、Gitの確定パス、子のフック報告と実画面を入力にする。負の対照は新しいUUIDの照合を外した隔離ビルドで、空入力欄と旧UUIDが揃った負例の失敗を観測する。本文を入れる前に利用者の入力が残っていれば送信せず、本文の後に承認画面や失効を入れるとEnterが届かないことを実PTYで確認する。本文とEnterのそれぞれの物理受領不明を確認し、再照会・再接続後の追加書込みが0回であることを観測する。T2、T4。
- AC4: 配布CLI、配布Vue、実TTYの既存入口を使い、元と子の識別と通知結果を実接続から観測する。回帰検証では、Codexの同じ場所への分岐、Claude Codeの同じ場所への分岐とworktreeへの分岐、Claude Codeのworktreeで選択した最初の知らせをそれぞれ確認する。先行の固定Rust配布版ではCodexがworktreeを拒否する。T3、T4。
- AC-I1: 既存の分岐の開閉からworktreeを選び、送信前の取消を実画面とGitの副作用で確認する。T3、T4。
- AC-I2: ダイアログまたは端末操作で選んだブランチ・通知を既存応答に束縛し、結果表示と実PTYのゼロ回・一回を照合する。T3、T4。
- AC-I3: 配布Vueと内外PTYへの通常キーで開始から確定または取消を操作する。T3、T4。
- AC-I4: 実子の workspace・pane・run と管理結果を入力に、元への復帰と現在の子への移動を観測する。T3、T4。
- AC-I5: 確認を開いた状態と閉じた後に実キーを入力し、PTYに届く通常キーを観測する。T3、T4。
