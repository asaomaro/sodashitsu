# 仕様 · 選択したSSH先のGitを画面で点検し、端末へ戻る

## 概要

選択中のSSH先Bのワークスペースで、既存Git画面を使って履歴・変更・差分を読み、閉じて同じ有効な端末に復帰する。ブラウザーはAの通常ログインと選択中の物理接続で四つの読取りを中継し、Bの現在のプロジェクトに対して既存のGit brokerを使う。

## 設計方針

既存のOpenSSH bridge、通常Git producer、Webのdialogを一つの操作としてつなぐ。Bのbrokerが認証済みの要求・現在のプロジェクト・子プロセスを所有し、Aのrelayは物理チャネル、Webは表示対象と端末の復帰を所有する。通常ログイン用の読取りをこの経路へ広げる範囲は既存の四POSTに絞る。

## 対象範囲

| 作業の境界 | 対象 |
| --- | --- |
| T1 Bの認可と読取り | Git HTTP、通常Git broker、既存terminal actorとPJ照合の利用。研究 A1。 |
| T2 既存SSHでの中継 | BのHTTP受理とHello、Aのpin・許可リスト・中継・物理チャネルの回収、Web transportの経路許可。研究 A2、A3。 |
| T3 画面と端末復帰 | `WorkspaceSession`、`Client.currentPaneStatus`、既存 `WorkspaceGit` の結果・取消・フォーカス。研究 A3。 |
| T4 配布物での受入 | 隔離したA/Bの実OpenSSH・実Git・Chromium・PTY、関連する既存Web/TUIの回帰、利用文書。研究 A4。 |

スコープはLinuxの通常ログインWebの読取り。Git書込み、遠隔TUIや管理CLIへの新機能、別のSSH実装、Git runner、旧版互換は [要件の対象外](requirements.md#対象外) に従う。

## 依拠する既存の事実

- Bでは `http/files/git.rs::grant` と `git_history/broker.rs::submit` がbridgeを拒否する。 `files/inspection.rs::{inspection_binding,with_inspection}` は同一ownerとPJ設定の世代、 `Repository::recheck` は開いたディレクトリの実体を再検査する。brokerは取消からsettledまで子と枠を所有する。 [研究 F1–F4・A1](research.md#判明した事実)
- `relay::{destination,admit}` と `dispatch::path_allowed` は固定パスを用い、Aはログインと物理pinを確認する。 `proxy::request_once` のPOST判定と `response_body` のエラー照合が現行の中継境界。 `MuxStream::peer_ended` には独立wakerがある。完全closeからBのHTTP handler drop、子回収に至るかは未確認。 [研究 F5–F7・A2](research.md#判明した事実)
- `WorkspaceGit` は取得世代、取消、状態再読取り、pane確認、一覧と差分、ネイティブdialogのキー操作を持つ。 `WorkspaceSession::openGit/closeGit` はローカルを前提にし、 `Client.currentPaneStatus` もローカル接続だけを確認する。 `MachineTransport` のbindingと `Client.summaryConnection` がremoteの同一物理世代を確認できる。 [研究 F8–F10・A3](research.md#判明した事実)
- 既存OpenSSH fixtureはA/Bで同じUUIDを用意し、別PJや物理切断を作れる。ローカルGitブラウザー試験には実Gitのmerge・部分PJ・差分・端末復帰がある。操作の根拠は既存Git UIとrootが直接確認したWAI-ARIA APG、VS Code、固定TSの操作・Git制約。 [研究 F11–F12・A4](research.md#判明した事実) [操作規範の比較](research.md#操作規範の比較rootによる一次資料の確認)

## インターフェース / データ構造

| 既存POST | 既存のJSON要求 |
| --- | --- |
| `/api/v1/files/git-history`、`/api/v1/files/git-status` | workspace UUID |
| `/api/v1/files/git-commit-diff` | workspace UUID、完全なコミットID、相対パスまたは `null` |
| `/api/v1/files/git-worktree-diff` | workspace UUID、`staged` または `unstaged`、相対パスまたは `null` |

- ブラウザーからAは `/api/v1/machine-channels/{scope}<既存POST>`。ログインcookieと `MachineTransport` が設定する `Soda-Machine-Connection-Id` でAのpinを検証する。Bへは固定のorigin-formパスと既存のJSON要求を送る。Gitの要求／応答型と相関項目を共有し、PJパス・run・資格情報・upstream hostを新たなwire入力にしない。
- 機能名は `git-read-v1`。BのHelloの既知capability列の末尾に足し、Rustのcodec・Webの列挙・許可表に揃える。Aではpinのcapabilityを本文処理前とhandlerの受理で見る。Bの経路は通常のHTTPとterminal roleに限定する。Git実行環境の可否は各要求で既存producerが判定する。
- brokerの内部所有は `Local(CallerGrant)` または `Bridge { caller: CallerGrant, actor: WeakActor }` の二形とする。HTTP入口は `Shared.actor` の有無と通常sessionからこの組を構成する。brokerは同一runtime、callerの現在性、bridgeの場合は `TerminalClient` actorによる同じsecretの所有とその物理actorの現在性を照合する。ローカルの形でbridge secretは受けない。
- WebのGit ownerはworkspace UUID、表示PJパス、pane UUID、run UUIDまたは `null`、pane status、接続確認関数を持つ。接続確認はローカルで `localManagementConnection()`、リモートで `summaryConnection()` を利用する。 `Client.currentPaneStatus` は既存引数の後ろに任意の接続確認関数を取り、既定は現在のローカル確認とする。Gitからは採取済みの同一接続確認を渡す。status要求に使う既存の `GET /api/v1/panes/{id}/status` でpane UUID、run、statusを照合する。

## 振る舞いの詳細

### Bで現在のプロジェクトを読む

1. GitのHTTP前処理で認可とmethodを、handlerで認可・JSON型を確認する。AとBが共有するパス判定は四経路の完全一致。認証済み端末actorの無いbridge経路、operator role、他runtimeのcallerは子を起動する前に拒否する。
2. Bのdocumentから `InspectionBinding` を確定する。workspaceとPJの世代、caller owner、actorを開始直前と結果送信前に確認する。ファイル指定は既存のliteral相対パス。Gitは現在のPJを開いた実体とrepoのprefixに固定し、処理後も実体を再検査する。
3. `Query::read` の既存producer・OperationPoolを使う。reply drop、旧actorの `ended()`、認証失効、shutdown、期限でcancelし、結果を破棄して既存のwait・settledまでGit枠を所有する。PJ再設定や削除を結果確定前に検知した場合は既存staleを返す。Webが対象変更を観測すると取消も届く。結果を確定した後の物理切断はBの既存IOガード、Aのpin再確認、Webの接続確認でも遮断する。

### A/B間の取消と結果の所有

1. Aの中継で四POSTをread-only観測として分類する。この分類だけがHTTP handlerのobserver dropを監視する。OPEN開始前の取消は送信せず終了する。OPEN発行後に取消・期限・pin失効が先に分かった場合は、後着のOPEN結果を引き取る。開いたstreamへHTTPデータを送らず閉じ、失敗したOPENも既存のdrainを確認する。
2. active中のobserver drop、pin失効、期限では既存の `abort_unsent` で未送信データを破棄してstreamを閉じる。輸送中フレームの処理は現行muxの扱いに従う。 `retired` または物理ownerの `physical_drained` が確認できるまで、Aのrelay jobは枠を所有する。完了した応答はAのscope・caller・サービスを再確認して同じobserverにだけ返す。
3. T2の冒頭で、同じactorのもとでGitの実子を動かしたまま一つのHTTPチャネルに方向別HalfClose、完全Closeを順に与える。HalfCloseだけでは通常応答を維持し、完全CloseではBのhandlerの受け手が消え、同じactorの別チャネルを維持したまま期限前にGit子を回収し、枠が戻ることを確かめる。通常完了も別に確認する。
4. 完全Closeから受け手消滅までを既存IOだけで保証できない場合は、BのGit HTTPに限ってチャネルの完全close／物理終了を観測し、handlerのfutureを落とす。既存の独立 `peer_end` wakerでclosing、チャネル消滅、物理切断を照合し、incoming EOFを終了条件に含めない。この観測を使うHTTPチャネルは既存WSの `peer_ended` と別であり、read wakerを取り合わない。drop後は既存brokerの `reply.closed()` が子を回収する。T2でbrowser側のobserver drop、Aの中継期限、物理detachも個別に確かめる。

### 画面で読む、閉じて戻る

1. 選択先が機能を広告し、既存のreadyと他操作の遮断条件を満たすとGitを開ける。対応外の接続先ではGit入口を出さない。開くとフォーカスは見出しへ移り、現在PJの履歴を読む。PJが未設定なら通信せずに案内する。
2. GUIの操作は既存の履歴・変更、ステージ済み／未ステージ、全体／単一項目、一覧へ戻る、更新。差分と未追跡本文はテキストとして描く。読取り・選択変更・更新のたびに不要な要求を取り消し、結果種別と現在のownerに合うものだけを採用する。ステージ削除と同名の未追跡は個別行のまま、それぞれ対象モードで選ぶ。
3. 結果はrequest generationと接続を照合し、同じWSのstateを再取得してからpane statusを確認する。要求の採用前にworkspace/PJ/pane/run/statusと接続を再照合する。観測したPJ変更・run交代・物理世代交代では古い一覧・差分・保留処理を破棄する。Bが返す `file_stale`／`file_changed`／`git_changed` や接続失効でも旧内容を消し、開き直しを案内する。BのPJ世代は受理から結果確定までを保護し、画面は受信した更新と再取得したstateで対象を照合する。Bの要求内・Webが観測したPJ変更では旧結果の採用を0件とする。両方の観測区間の外でPJが元に戻る変更や、同じパスのディレクトリ実体が要求間で連続することは証明できない。この境界は受入記録にも明記する。
4. Tab/Shift+Tabはdialogの内部、Escapeと閉じるボタンは終了、差分のスクロール・キー・貼付は背後のPTYから隔離する。閉じると保留要求を無効にする。最後に同じready接続・workspace/PJ/pane・running runであることを再確認する。その間に利用者が別のフォーカスを選んだ場合は処理を打ち切る。対象が一致して端末が入力可能なら同じ端末へ、対象を失ったときは操作可能なGit入口か現在のUIにフォーカスを置く。

## ドメイン固有の考慮

- Gitの同時実行は既存producerの2枠を通常ローカル、今回のbridge、既存operatorの読取り等で共有する。履歴150件、変更2000行、実Gitの標準出力1 MiB、JSON応答3 MiB、未追跡UTF-8の読取り512 KiB。A/Bで四経路の本文上限は履歴・変更一覧が1024 bytes、差分二種が16 KiB。Aの四経路の応答も3 MiBを上限とする。 [既存のGit契約](../../../docs/workspace-git.md) [要求サイズの定義](../../../crates/workspace-files/src/limits.rs)
- 既存のBのGit 8秒、Aのrelay 8秒、Web HTTP 12秒、B HTTP接続 20秒を保持する（[研究F7の定義・根拠](research.md#判明した事実)：`git_history/broker.rs::DEADLINE`、`machines/proxy.rs::DEADLINE`、`web/src/client.ts::http`、`runtime/transport.rs::HTTP_LIFETIME`）。Aの観測期限はBに到着する前に始まり、先に切れればA側の取得不能とする。接続を開きかけた範囲の回収や、すでに起動したBの子の回収は、利用者の待機が終わっても既存ownerが引き継ぐ。
- 配布物のGit読取りは既存の実行制約・Linux confinement・実体確認を使う。受入は隔離state/port・実OpenSSH・実Git・Chromium・PTY。Gitの作業ツリー・index・参照の変更検出をブラウザーの可視結果と併せて行う。 [Rust版の作業規約](../../../AGENTS.md) [ブラウザーからの観測規約](../../conventions/e2e-observe-browser.md)

## エラー処理 / 異常系

| 条件 | 利用者・中継に見える結果 |
| --- | --- |
| 未対応、Aの期限・切断、relay応答の不成立 | 該当能力のない接続では入口を隠し、AもGitを転送しない。Aで期限・切断・転送の不成立が先なら既存の `503 machine_unavailable` を用いる。Bで確定して通過した `504 file_timeout` は区別する。 |
| 認証失効、物理接続・scope不一致 | A/Bは拒否し、古い応答を採用しない。該当dialogを無効化し、再接続で自動的に旧読取りを再送しない。 |
| Gitが返すアプリケーションエラー | Bの定形status/codeのみを四経路で通す。既存file系とGit固有の409、413、429、503、504等を区別する。新たなcodeは設けない。未知・不一致のエラー、非JSON、上限超過、異常な応答は中継で拒否する。 |
| 非リポジトリ、空、未追跡 | 既存の成功応答を使い、未設定・通信失敗・空を区別する。 |
| UIで取消、古い結果・フォーカス復帰 | 一覧へ戻る・更新・閉じる・unmountで必要な範囲を取り消す。閉じたdialogの結果や新しいフォーカスに遅れて手を加えない。 |

## 受け入れ基準との対応

- AC1: 入力はWebの機器選択から得るscope/物理接続と、Bのworkspace documentにある現在PJ。A/Bに同名ファイルと異なる内容を置いてBだけを表示し、部分PJでは外側を除く。
- AC2: 入力はGit画面の履歴・変更・モード・行・全体の選択と、Bの既存四producerの応答。実Gitの変更一覧、ステージ済みと未ステージ双方の全体／単一差分、未追跡本文、履歴からのコミット差分、一覧復帰と更新を確認する。
- AC3: 入力はAの通常ログイン、本人の現在pin、Bのterminal actorとworkspace設定、検証したJSON。capability欠落、別権限、古い対象、誤った要求や応答、上限超過を拒否し、隔離repoの作業ツリー・index・参照の前後が一致する。
- AC4: 入力はWebの取消、Aのobserver・pin・期限、Bのactor・チャネル・認証失効、ブラウザーのstate/pane status。実muxと実子で取消と枠回収を、遅延ブラウザー応答でPJ/run/物理交代後の無効化とフォーカス保護を確認する。
- AC5: 入力は固定コミットの配布物と、同名・別内容を持つ隔離A/Bの実OpenSSH/Git/PTY。Chromiumの利用画面と送受信から狭幅と機能・無効化・端末復帰を確認し、ローカルGit Web/TUI、既存machine Webの関連回帰、別worktreeでの起動を確認する。 `docs/workspace-git.md` に対象・上限・再検証入口を記す。
- AC-I1: 入力は選択中のscopeのcapabilityとGit入口、閉じるボタン／Escape。対応先だけで開き、既存dialogで終了する。
- AC-I2: 入力は履歴、変更、モード、対象、更新・閉じるの操作、設定PJとGit応答。取得中・空・未設定・非リポジトリ・失敗を区別し、保留結果は閉じた後に表示しない。
- AC-I3: 入力はブラウザー上のTab/Shift+Tab、Enter、Escapeとスクロール操作。見出しから選択まで辿り、差分を読んで一覧または元の作業に戻れる。
- AC-I4: 入力は保存した接続・workspace/PJ・pane/run/status、現在のstate、pane status応答とフォーカス変更。開くと見出し、閉じると同じ有効な端末、失効時は現在の安全な入口へ移り、後から選んだフォーカスを尊重する。
- AC-I5: 入力はdialog内のキー・貼付・スクロールと閉じた後の端末入力。ブラウザーのWSでdialog中のPTY入力が増えず、閉じた後にBの同じrunで入力と出力を観測する。
