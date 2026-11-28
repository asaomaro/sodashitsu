# 仕様 · 選択したSSH先のGitを通常TUIで点検する

## 概要

Linuxの通常TUIで、登録SSH先を選んだ後に `Ctrl+B G` で現在のPJのGitを読む。選択済みEndpointから既存の四POSTを使い、同じscopeでPJとrunを確認する。既存のGit画面と端末復帰を使い、観測した失効では旧内容と要求を破棄する。 [要件](requirements.md)

## 設計方針と対象範囲

| タスクの目安 | 変更または追加する場所 | 責務 |
|---|---|---|
| T1 遠隔Git読取り | `crates/tui/src/connection/{machine,git,tab}.rs` | 広告の解釈、四POSTとstatusの選択先固定、応答・期限・取消。 |
| T2 通常TUIのGit閲覧と復帰 | `crates/tui/src/view/tab.rs`、`view/tab/{git,machine}.rs` | 能力による入場、既存キー、表示の所有、失効、同じrunへの復帰。 |
| T3 通常入口の検証と利用手順 | `scripts/smoke`、新しいTUI遠隔Git用ドライバ、必要な私設fixture、`docs/{tui,workspace-git}.md` | 現在の実TTY画面と実PTY、A/B中継、実Git、負対照、再検証入口。 |

Git用HTTPの接続と応答は `connection/git.rs` 内で扱う。管理WS、Aの中継、Bの認可・Git broker、server API・応答型、権限の境界は既存を使う。サーバー・Web・CLI/MCPの機能追加や汎用HTTP基盤の抽出は対象外。 [調査A1〜A5](research.md#実装アンカー)

## 依拠する既存の事実

- `Endpoint::scoped` はUnixソケットとbindingを所有し、一般の `send` は遠隔Endpointを接続前に拒否する。通常の `current_run` はscoped statusを送れるが、Git用statusの404と既存の `same_git_run` には意味の差がある。 `git_project` の管理WSは遠隔Endpointを扱える。 [調査F1・F2](research.md#f1-選択先のendpointと機能広告q1) [Gitのstatus型](../../../crates/tui/src/connection/git.rs#L111)
- 四POSTは `git-read-v1`、現在の通常ログイン・scope・物理接続をAで照合し、Bのterminal actorとPJ世代をBで照合する。Bのbrokerは応答受け手の消滅・失効・期限で取消し、Git子の物理回収まで枠を所有する。 [調査F3・F4](research.md#f3-四postの契約とエラーq2) [Bの回収](../../../crates/server/src/runtime/git_history/broker.rs#L616)
- Git閲覧は既存の `Requests` と `RequestTask`、投影休止、`paused_overlay_event`、`connect_tab` と `display_tab` を使う。管理WSでPJ変更を観測できる。投影購読の休止中はrun変更の通知を受ける契約がなく、ローカルTUIの表示済み本文は取得時点の記録として残る。 [調査F5](research.md#f5-表示中に観測する変更と端末復帰q3) [ローカルの表示契約](../../../docs/workspace-git.md#画面で見る)
- キーと画面は現行ローカルTUIに実装済み。固定TSで主担当が確認した選択接続と差分モード、現行遠隔Webで受け入れた対象失効時の処理も照合した。 [調査F6](research.md#f6-操作を照合した三つの既存例q4)
- 既存の `outer` は実TTYで通常起動を観測でき、`Peer` はシステムOpenSSHから試験用SSH対向と実B bridgeをつなぐ。同じ絶対パスに別内容をbindするOS構成は主担当の試験で確認済み。そこに製品を載せた結合は今回の検証対象。 [調査F7・F8](research.md#f7-試験fixtureの再利用範囲q4) [OS試験記録](evidence/private-mount-probe.json)

## インターフェース / データ構造

### 選択先とHTTP

- `RemoteCapabilities` に `git_read` を一つ加え、既知一覧の `GIT_READ_CAPABILITY` の完全一致から設定する。`workspace` / `terminal` の既存選択条件は維持し、Git能力は機器選択の必須条件にしない。TUI crate内の `Endpoint::git_supported(&self) -> bool` をT1のGit HTTP入口とT2の入場に共用する。ローカルは `true`、遠隔はbindingの `git_read` を返す。`Signals.git_supported` はローカル通常起動で `true`、`attach_viewer` で選択・復元したEndpointから毎回設定する。
- `git_read` の既存四POSTとGit用pane status GETは、Git専用の私有HTTP関数で送る。ローカルは既存のローカル接続・パスを使う。遠隔は `Endpoint.remote` のUnixソケットと `RemoteBinding.route` から `/api/v1/machine-channels/{scope_id}` を付け、`Soda-Machine-Connection-Id` に同じbindingの物理IDを1つ付ける。パスは四つの固定Gitパスまたは型付きpane UUIDのstatusだけとし、呼出し元がupstream hostやprefixを指定する入口を作らない。遠隔Gitの能力とbindingを確認できない場合は照会を開始せず、ローカルへのフォールバックは行わない。
- 接続、HTTPハンドシェイク、応答ヘッダーと本文を同じfutureが所有する。`connection/machine.rs::owned_exchange` の接続所有を参考に、Git専用処理ではステータスを一律変換せず、HTTP statusと制限済み本文をGitパーサに渡す。futureを破棄するとUnix接続も閉じる。一般の `Endpoint::send` と `owned_http` の契約は維持する。

| 呼出し | 正常上限 | 検査 |
|---|---|---|
| 四POST | 応答3 MiB。A/Bの既存要求制限は履歴・変更1,024バイト、差分16 KiB | JSON Content-Type、Content-Lengthがある場合は値と上限、実本文の上限。既存 `History`、`Changes`、`CommitDiff`、`WorktreeDiff` のパーサで version、workspace UUID、commit IDまたはmode、件数と相関条件を検証。 |
| Git用pane status GET | 応答8 KiB | 既存のpane UUID、`terminal: null`、稼働中のrun UUIDと正のpidの検証。正常な非稼働はHTTP 404と区別する。 |
| HTTPエラー | 応答16 KiB | Git POSTはJSONの既存の厳密なstatus/code表を維持する。遠隔ではAが実際に返す機器エラーのstatus/codeを別に照合する。 |

Git POSTの成功後は管理WSの `git_project` でPJパスを確認し、Git用status GETで同じpaneのrunを確認する。失敗したPOSTの後にはこの二つの照合を開始しない。遠隔の一連の読み取りはタスク開始から12秒に収め、PJのWS確認も残り時間内で最大10秒とする。A/Bの既存8秒のGit期限を広げない。ローカルには既存のHTTP・statusの各期限を使い、従来外側期限がなかったPJのWS確認にも10秒を適用する。処理は同時に一つで、POST、PJ確認、status確認を順に行う。 [現行の上限・型](research.md#f3-四postの契約とエラーq2) [既存の期限](research.md#f4-取消と予算q2q3)

### 表示の所有

- Gitを開いた時点のEndpoint、`connection_epoch`、同じ `TabScope`、PJパス・`project_generation`、pane UUIDと元の `Option<Target>` を用いる。遠隔Endpointは `RemoteBinding` のrealm・scope・物理IDを保持する。画面と保留要求はこの一回の `show_git` が所有し、既存の `Requests` 世代と項目・モードで結果を照合する。画面外の永続状態や新しいwireフィールドは追加しない。
- T1の `connection/git.rs` は遠隔HTTPで確定した認証失効・機器失効・BのPJ失効を `GitError` の対象失効の枝として返す。既存の成功型とローカルのエラー分類は維持する。T2の `view/tab/git.rs::fetch` はその枝に加え、要求後にPJ・runを照合できなかった場合を表示無効化の対象として返す。`show_git` はエラーの表示文字列による判定を増やさず、失効分類を受けて画面を更新する。機器ラベルはViewerが既に保持している選択先の表示名を使い、遠隔Gitの見出しに列幅内で表示する。画面は既存の一覧・差分・状態欄を使い、ローカル画面の取得時点の記録の扱いを維持する。 [既存Git画面](../../../crates/tui/src/view/tab/git.rs#L67) [Viewerの生成とlabel](../../../crates/tui/src/view/tab/machine.rs#L90)

## 振る舞いの詳細

1. 既存の `Ctrl+B G` で入場する。`Signals::handle_action` の遠隔向け一括拒否からGitを切り出す。`GitKey::Open` は既存の `suspend_input` より前に `Signals.git_supported` を確認する。能力なしは現在の端末に利用不可を表示し、入力停止やGit照会を始めない。対応先の `Open` は既存の遷移条件と投影休止へ進み、閲覧中のキーとEscも既存Gitルートへ通す。他の遠隔補助操作の判定は既存どおり。
2. PJ未設定では既存の案内だけを表示する。要求を発行したら `Loading…` を描く。既存の `h` / `c`、上下・Enter、`a`、`s`、`r`、左右・PageUp / PageDown、Escで操作する。前のパッチを新しい差分の位置に表示しない。項目・ページ・モードの変更、差分から戻る、閉じる操作では既存要求世代を進め、不要なキューとタスクを取り消す。
3. 遠隔では保留結果を採用する前に、すでに観測できる管理WSイベントとGit操作を先に反映する。既存overlayが描画時に受信して `queued` に入れたイベントも対象にし、PJ世代・要求世代・選択項目と入力先を照合する。`state_changed` で検出したPJ変更・タブ構造失効、管理WSの閉鎖、確定したscope・認証・BのPJ失効、成功したPOSTの後のPJ・run不一致や照合不能では、保留結果と表示済みの旧内容を無効にする。通常のGit失敗は取得失敗を表示し、同じ選択に属する取得済みのスナップショットを保持する。モードや項目を変えた時の既存の差分消去は適用する。その失敗だけをrun交代の証拠にしない。
4. 同じGit画面に留まる失効では、履歴・変更・差分と旧選択、再読取りに使う `last_diff`、保留中・未送信要求を消去し、再度の照会を止めて開き直しを案内する。処理中にWSが閉じた場合はタスクを破棄し、既存の遠隔切断画面へ移って旧フレームを置き換える。描画と受信が重なる場合はすでに送った出力を取り消せないため、観測後は旧内容で次の入力や結果を処理する前に無効化した画面を描く。Escは失効後も処理する。
5. runの独立した通知やidle時のstatusポーリングは加えない。投影休止中のrunは成功したGit POSTの結果を採用する前と閉鎖時に確認する。既存管理WSで観測できる変化は受信時に処理する。観測していないidle中のrun交代、観測間で元に戻るPJ、別要求間に同じパスが同一実体であることは、この利用経路では保証しない。
6. Escで閉じる場合は最初に要求を取り消し、入力を停止したまま同じEndpointで `connect_tab` を待つ。旧pane UUID・run UUIDの組が新接続のターゲットにあり、同じbindingとタブであれば元paneへ戻る。run交代後は既存のペイン再選択を要求する。scopeや接続を失った場合は機器の再選択へ導く。`display_tab` と通常投影の描画・ACKと入力隔離の経路を通す。入力を復帰する前のキーと貼付けは背後のPTYへ渡さない。

## エラー処理 / 異常系

| 入力 | 利用者から見える扱い |
|---|---|
| 機器に能力なし、PJ未設定 | それぞれ利用不可、PJ未設定を表示。四POSTはA/Bとも0件。 |
| 正常な空、非リポジトリ | 既存の結果型と状態欄で区別。空の差分を取得失敗として表示しない。 |
| Bの上限、期限、その他のGit拒否 | 定形status/codeを照合して理由を表示。中継の8秒が先に切れる場合は接続先の取得不能として表示する。 |
| Aの `authentication_required`、`machine_changed`、`machine_not_found` | 認証またはscopeの失効を旧結果の無効化と再選択の扱いにつなぐ。 `machine_unavailable` は中継期限も含むため汎用の取得不能として表示し、別に失効を観測した場合に旧結果を無効化する。 `machine_busy` の取得枠不足と、`machine_invalid` の不正要求は失敗を表示し、旧scopeに自動再送しない。 |
| Git用statusの404と正常な非稼働 | 404は消滅または確認不能。正常な非稼働は元から `None` のときのみ同じ状態とみなす。稼働の元runと異なる場合は旧内容を無効化する。 |
| 壊れた応答、未知のstatus/code、本文上限違反 | プロトコル失敗として結果を破棄。応答内容を任意の端末制御として表示しない。 |

## ドメイン固有の考慮と検証

- サーバーは既存の2枠、8秒、出力1 MiB・JSON3 MiBを使う。取消試験は画面の反応、クライアントHTTPの終了、Aのチャネル終了、実Bの子回収を別々に記録する。結合テストでは私設repoだけで `.git/config` をFIFOに替え、実サーバーのGit子が開始済みと確認してEscを送り、期限前の子回収と後続の正常要求を確認する。終了時に通常ファイルを復元する。 [実回収に関する調査](research.md#f4-取消と予算q2q3) [既存の保留試験](../../../scripts/smoke_terminal_git_pending.py)
- A/B実サーバーは私設state・port・資格を使う。私設user/mount namespace二組で別repoを同じ絶対パスにbindし、同一workspace・pane UUIDと同じPJ文字列を持たせる。bindするのはrepoのパスだけとし、state、実PTY受領ログとfixtureプログラムはPJ外の私設パスに置く。A/Bに別の履歴・差分の番兵を入れ、Bの部分PJ外のコミット・ファイルにも番兵を置く。BのbridgeもBのmount namespaceへ入れ、起動PID記録と名前空間を照合する。実Git子の監視は `unshare` wrapperのPIDを使わず、実サーバーPIDを使う。二つの実repoの比較は、作業ツリー・index・参照と `.git/objects` のファイル名・内容ハッシュを含める。 [OS試験](evidence/private-mount-probe.json) [既存のA/B設定とGit snapshot](../../../scripts/machine_web_fixture.py#L65)
- `outer` と実PTYで通常TUIを起動する。Git画面は `clear_and_heading` の `CSI 2J` から次のクリアの直前までを実バイトで確定し、記録した列・行数とその区間を既存の `smoke_terminal_viewer.py::screen` に渡す。現在のセルは既存の `observe-tui.mjs` と `@xterm/headless` が復元する。必要な再描画は私設TTYのresizeで起こし、機器・状態・本文の固有文字列を現在フレームで確認する。Nodeは試験のみ。既存のlockと観測スクリプトのハッシュを照合し、別worktreeで必要な場合は既存 `web/node_modules` を読み取り用リンクで参照する。 [Gitフレームの開始](../../../crates/tui/src/screen.rs#L26) [既存の画面観測](../../../scripts/smoke_terminal_viewer.py#L473) [既存VT観測スクリプト](../../../web/scripts/observe-tui.mjs)
- Git閲覧中は固有キー・固有のブラケット貼付け・PageDownとSGRホイールを実TTYへ送り、差分のスクロールを現在フレームで確認する。差分から一覧へ戻った後、閉じるEscに起因する新しい復帰WSの `welcome` を私設SSH fixtureで保持し、そのチャネルの到達で復帰開始を確認する。解放前に別の識別キー・ブラケット貼付け・スクロール入力を書き切る。待ち時間を入力の境界に使わない。解放後は復帰した同じpane・runの現在フレームと対応する投影のACKを確認し、その後に新しい識別キーを一度だけ送る。A/Bの実PTYログで閲覧中と復帰前の入力が各0、新しいキーがBの同じrunに1回だけ届くことを照合する。 [既存の復帰WS](../../../crates/tui/src/view/tab/git.rs#L531) [私設SSHのフレーム観測](../../../scripts/smoke_machine_ssh.py#L455)
- 機能なしは、能力が省かれたscope応答を供給する私設のTUI接続fixtureで、通常端末の利用不可表示と入力継続を確認する。接続クライアントの私設Unix listenerでも、四POSTとGit用statusの接続が開始されないことを確認する。対応ありの実SSH結合とは証拠を分け、サーバーに観測用フックを追加しない。 [機器能力とUnix接続の既存試験](../../../crates/tui/src/connection/machine.rs#L325)
- 遅延応答の比較では、既存の私設SSH fixtureのフレーム観測を使い、対象のGit HTTPチャネルを識別して応答を留める。管理WSの更新を通して旧内容の無効化を現在フレームで見届けた後、まだ開いていれば応答を解放して不採用を確認する。取消で閉じた場合は実チャネルの終了と旧内容の不採用を確認し、閉じたチャネルに応答を注入しない。既存brokerのPJ世代・回収試験も使う。物理接続交代や認証失効は既存のscope・私設lease試験と通常TUI切断の観測を組み合わせ、単独で再現できた範囲を記録する。 [SSHフレーム観測](../../../scripts/smoke_machine_ssh.py#L455) [Bの所有試験](../../../crates/server/src/runtime/bridge/service_tests/git_owner.rs#L213) [実TTYでの交代fixture](../../../scripts/smoke_terminal_machine_selection.py)
- 全ソースとfixtureを凍結してから、主担当が実行前確認を行う。既存release targetと `--release --locked` を用いて、変更したTUIの単体と通常入口の実SSH結合を新候補で確認する。関連中継の既存単体証跡は、server側と依存・試験のソースが一致することをハッシュで確認できる場合に再利用する。変更範囲にWebと配布資産が含まれない場合は凍結時の資産ハッシュを照合して再利用する。新規Web全量build・全量試験はこの経路の検証に含めない。 [リポジトリ規約](../../../AGENTS.md)
- 固定した正例の製品バイナリとテストバイナリ、ソースとfixtureのハッシュ、実行argv・終了コード・生ログを保存する。負対照は一度に一条件。接続先の対照ではGit POSTだけをAの同一Unix入口の生パスへ故意に送らせ、BでのPJ・run確認は残す。同じPJ文字列とworkspace UUIDによりA側で読み取れた結果の固有番兵を現在フレームに捉え、対象取り違えの判定で失敗させる。失効の対照は旧結果が表示済みで保留・未送信要求がない時点でBのPJを変更する。観測したPJ交代から表示済み内容を消す箇所だけを外し、失効の案内が出た現在フレームに旧番兵が残ることで失敗させる。両方とも無関係な起動・fixtureタイムアウトを失敗の根拠にしない。各変異候補を再ビルドし、元ファイルに戻すたび `cmp` とハッシュで復元し、保存した同じ正例を同じ試験で再確認する。途中で見つかった不具合に回帰試験を加える場合も、修正箇所だけを戻した候補で失敗と生出力を記録する。 [退行対照の規約](../../conventions/regression-negative-control.md)
- 各タスクを検証・必要な独立点検の後にローカルコミットする。crossと新しいコンテキストの最終レビュー、コミット済み別worktreeからの通常起動、strict確認を行う。このworkでのpushやPRは行わない。 [作業方針](../../../AGENTS.md)

## 受け入れ基準との対応

- AC1: 入力は私設mount namespaceの同一PJパス・同一workspace/pane UUIDとA/B別の実Gitデータ。通常の機器選択と固定scopeの四POSTを使い、Bの部分PJのみに履歴・変更・差分が限られることを現在フレームで照合する。
- AC2: 入力は実Gitのmerge・参照、同じファイルのstaged/unstagedと未追跡、TTYからの `h` / `c`、選択、Enter、`a`、`s`、Esc、`r`。既存結果型を使い、各差分・一覧復帰を画面で確認する。
- AC3: 入力はEsc、保留したHTTP応答、管理WSで観測するPJ変更・接続失効、成功した後続POSTの照合または閉鎖で観測するrun交代、私設のscope/認証失効。要求取消と現在フレームの無効化、子回収、旧runへ復帰しないことを照合する。
- AC4: 入力は能力なしのscope、PJ未設定、実Gitの非リポジトリ・空・上限・期限、応答保留のfixture。画面上の区別、能力なしのA/B照会0、Gitの前後の作業ツリー・index・参照・オブジェクト同一性を確認する。
- AC5: 入力は凍結した正例と個別変異候補、実SSH・実Git・TTYからのキー/貼付け、実PTY受領ログ。閲覧時0と同run復帰後1、負対照の期待失敗、復元、別worktree起動、利用文書と独立最終レビューを記録する。
- AC-I1: 入力は通常TUIの `Ctrl+B G` とEsc、保留したAPI。既存overlayを開閉し、差分から一覧へ戻り、後着結果で再表示しない。
- AC-I2: 入力は履歴・変更・モードのキーと選択、空・失敗のAPI結果。既存の画面状態と現在要求の世代で、対象と取消を判定する。
- AC-I3: 入力は外側実TTYへ送る既存のキー列。開く・選ぶ・差分を読む・更新・閉じる・端末復帰を通す。
- AC-I4: 入力は機器・タブ・pane・runの選択と復帰時の `connect_tab` の結果。元ターゲットと一致するrunへ戻り、交代時は選び直し、後着処理が画面や入力先を奪わない。
- AC-I5: 入力は閲覧中と復帰WS応答を保持した間に実TTYへ入れるキー・ブラケット貼付け・スクロール、A/Bの実PTYログ、復帰した現在フレームと投影ACK。両区間の入力0と、同じ有効なrunへの復帰後に一度送ったキーの受領1を確認する。

## architecture工程の判定

特別なarchitecture工程は挟まない。モジュールの責務と依存方向は既存の接続・Viewer・brokerのまま。別の構造や共有基盤の選択はなく、変更する状態は既存の能力、要求世代とViewerの観測済み失効。外部スキーマは既存のままで、上記のT1〜T3へ直接分けられる。共通プロトコル4.5の四条件に該当しない。 [判断記録](decisions.md)
