# 仕様：通常CLI・TUIでPJの規約とスキルを参照する

## 概要

通常ログインのCLIから候補一覧と選んだ本文・付属資料を別コマンドで取得する。通常TUIでは現在のローカルworkspaceと設定PJを表示し、種類の指定から参照、元の端末への復帰までを一つのオーバーレイで扱う。両者はサーバーの現行参照契約を共有する。[要件](requirements.md) [調査](research.md)

## 設計方針と対象範囲

- `crates/sodactl` の通常 `workspace` family に `reference`、`crates/tui` の通常ローカルtabに参照オーバーレイを追加する。DTOは既存workspace path依存 `sodashitsu-work-inspection` から取得する。
- 参照するファイル・候補の権限、探索、版、サーバー側保有期限、受理したIOの終結は既存サーバーが所有する。クライアントは要求との相関、利用者が現在見ている画面への適用、表示と復帰を担う。
- 手順とヘルプ、分離fixtureと正式smokeを追加する。対象はLinuxの通常CLIと通常ローカルTUI。固定pane/tab、SSH、担当ペイン操作、Vueへの変更、ファイルの実行・導入・編集は範囲外。

## 依拠する既存の事実

| 既存事実 | 照合先 |
| --- | --- |
| 通常CookieのPOSTと有限エラー、厳密なDTO、本文SHA-256 | `crates/server/src/runtime/http/work.rs::{routes,input,error_parts}`、`crates/work-inspection/src/{contract,codec,limits}.rs`（P2–P4） |
| PJ専用epochと現在のcatalogue、同一session、期限、IO枠の所有 | `crates/server/src/runtime/work/{mod,owner,records}.rs`、`runtime/files/{inspection,scope}.rs`（P5–P7, P19） |
| 候補と相対資料の実体・原文を読取りの際に検査 | `crates/work-inspection/src/{read,catalogue,sources}.rs`（P8） |
| 通常CLIのURL/CA、Cookie、有限応答・HTTP | `crates/sodactl/src/{workspace,machines,client}.rs`、`workspace/{files,work}.rs`（P13） |
| 管理接続のgrantに結び付くworkspace/epoch/global source_revision | `crates/tui/src/connection/local_workspace.rs::Endpoint::workspace_catalog`、`crates/server/src/runtime/apps/catalog.rs::Broker::catalog`、`runtime/panes/source.rs::{current_with_revision,with_version,publish}`（P7, P12） |
| 各PJ変更の世代、実state_readと実run観測 | `crates/tui/src/connection/tab.rs::{receive,read_selection_state}`、`connection/git.rs::verify_git_run`、`view/tab/local_work.rs::verify_observation`（P11, P14） |
| 操作の隔離、原文と端末描画の分離、元runの復帰 | `crates/tui/src/{input,interactive,view}.rs`、`view/tab.rs::{Signals,write_overlay,paused_overlay_event}`、`view/tab/local_workspace.rs::local_workspace_restore`、`view/tab/local_workspace/{render,editor}.rs`（P14–P15） |
| 現行HTTPの隔離基線と実PTY・ACKの再利用点 | `scripts/smoke_work_inspection.py`、`scripts/smoke_terminal_workspace_management.py`、前workの通常local work smoke（P16–P17） |

一次照合のシンボル・制約・基線は [primary-notes.md](primary-notes.md)。現行HTTPの基線に加え、固定sodaの私有環境で元の実管理接続から前stamp、一時管理WSによるstate_read・切断、元接続から後stampの順を3回実行し、毎回epochとrevisionが一致した。新しい端末入口の検証はT1–T3で行う。

## 共通契約

| 操作 | POSTする厳密な型 | 成功を採用する条件 |
| --- | --- | --- |
| 一覧 | `/api/v1/work/inspect`、`InspectRequest(workspace_id, kind)` | `InspectReply`をstrict parseし、workspaceとkindが要求と一致。期限と件数を検査する |
| 本体・資料 | `/api/v1/work/read`、`ReadRequest(catalogue_id, item_id, path)` | `ReadReply`をstrict parseし、catalogue/item/pathが要求と一致。SHA-256が原文UTF-8に一致 |
| TUIの本体 | 上記で明示 `path:null` | 一覧で選んだ候補のversionとも照合してから採用する |

- `path:null` が規約またはスキル本体。資料は選んだスキル内のliteral相対 `FilePath`。空・絶対・親移動・禁止成分・`SKILL.md`資料指定は既存型/契約で拒否する。資料のversionは資料本文の版として検証する。
- 通常Cookieで認証する。要求は16 KiB、成功応答は3 MiB + 16 KiBまで。エラー応答は16 KiBまで。status、JSON Content-Type、宣言と実測の長さを調べ、共有DTOの深さ/件数/未知・重複キー/必須nullを検査する。
- 一覧は規約64件、スキル256件まで。partial、有限の診断codeと件数、duplicates、補完と非標準名の印は意味を保って伝える。候補ごとにID、source role/ancestor、相対path、版を保存する。候補は実行許可や実エージェントの有効な一覧を表さない。
- サーバーのcatalogueは発行後15分までで、同じsession/PJ/kindの新しい一覧取得で置き換わる。readは期限を延長しない。既存IO枠とPJ専用epochが別session、PJ交代、実ファイル交代を扱う。読めた版は一時点の観測であり、後続のFS変更は次の読取りで判明する。

## 通常CLI

```text
sodactl workspace reference list --workspace UUID --kind claude|codex --url URL [--ca-file ABS]
sodactl workspace reference read --catalogue-id UUID --item-id UUID [--path REL] --url URL [--ca-file ABS]
```

- `workspace.rs::run` の通常dispatchから受け付ける。既存のoption pairs、厳密なcanonical nonzero UUID、URL/CA検証、`machines::Server` のSODA_SESSIONとCookieを使う。重複、未知、不要、欠けたオプションは入力エラー。listと別プロセスのreadには同じURL/通常sessionを使う。読みたいIDは利用者がlistから渡す。
- 利用者は既存の `sodactl workspace project get --workspace UUID --url URL [--ca-file ABS]` でUUIDに対応する設定PJを確認してからlistへ進む。この確認は別コマンド時点の観測であり、参照DTOにPJパスの原子的証明を追加しない。
- 省いた `--path` はwire上の明示null。readはcatalogue/item/pathだけを指定する公開契約で、CLIは過去のlistの内容を保持しない。版比較の入力を持たないため、read reply自体の原文SHAと要求相関を検証する。
- listはstdout採用の直前にも現在UTCと `expires_at` を比較し、期限が経過していれば `unobserved/catalogue_expired`、終了1、成功stdoutなしとする。UTCを取得できない場合も `unobserved/invalid_response` で拒否する。CLIの後続readの期限はサーバー判断を使う。
- 有効な応答をすべて検証してからstdoutへ一行のJSON `{"phase":"observed","result":<strict DTO>}` を書き、正常書込みで0。JSONの文字列値をデコードすればCRLF・TAB・UTF-8と原文SHAを再現できる。直出力するJSON内のC0/C1、DEL、Bidi制御はJSON escapeにして端末へ渡す。成功DTOを有限に再シリアライズし、必要なUnicode escapeを施す。1入力byteを最大6 output bytesと見積もり、既存のDTO上限と外側の固定キーから最終出力上限を計算する。
- 失敗はstderrの一行のJSONに有限の `phase` / `code` と分かった正規IDだけを出す。 形は `{"phase":"not_sent|rejected|unobserved","code":"有限code","known":{}}` とし、knownには検証できたworkspace_id/catalogue_id/item_idだけを該当する範囲で含める。成功とエラーの双方で端末制御文字をJSON escapeする。phaseは送信前の `not_sent`、契約上の拒否 `rejected`、通信・不正応答・不一致等の `unobserved`。完了検証前に成功をstdoutへ出さない。
- エラー終了コードは引数/構文/ローカル入力2、認証・通常アクセス拒否3、それ以外1。未設定や形式不正のローカル資格は既存の入力扱い。既存HTTPS検証（明示CA可）またはloopback HTTPとHTTP期限10秒を使う。redirect、proxy、再送、stdinの本文受取り、別の対象への切替を設けない。
- 完了前のSIGINTは通常のOS中断に従い、shellでは通常130で終了する。停止後に結果を出力・再試行しない。既存サーバーの受理済みIOはworkerが収束まで所有する。
- CLIが証明できるのはサーバーの公開時点までのPJ/資格/期限と要求相関。通常応答にPJ・実management connection・source revisionの証明は含まれない。別プロセスのreadはサーバーの現在性判断を受ける。

## 通常TUIの画面と入力

`Ctrl+B i`（小文字）で開く。通常起動の引数なし/明示state-dirの両方で同じ操作。現在のworkspaceと設定PJは安全化した表示にし、種類を明示選択する。PC名や資格を見せる必要はない。プレーンキーとCSI-uを同じ操作へ振り分ける。種類を選んだ後は取得中・一覧・本文・失敗の共通見出しにCodexまたはClaude Codeを残し、種類未選択だけその旨を示す。

| 状態 | 操作と結果 |
| --- | --- |
| 種類選択 | 上下でCodex / Claude Code、Enterで取得。開いた時点では取得しない。Escで端末へ。PJ/runが利用できなければ状態と戻り方を表示 |
| 一覧取得中 | Escで取得を取り消して種類選択へ。tで種類選択、Ctrl+Rで同種別の取得を差し替える |
| 一覧 | 上下・PageUp/Down・Home/Endで可視選択を移動。Enterで選択候補の本体、スキル選択時のpで資料パス入力。tで種類選択、Ctrl+Rで同種別を明示更新、Escで端末へ |
| 絞り込み | 一覧で / を押して最大1,024 bytesの文字入力。Enterで適用、空なら解除、Escで編集中の変更を破棄。名前・説明・相対path・出所ラベルに対するliteral部分一致。結果なしの場合は選択なし |
| 資料パス | 最大4,096 bytesの一行の相対path。Enterで既存型検査後に資料読取り、Escで一覧。エラーは有限の説明を表示し修正を待つ |
| 本体・資料の取得中 | Escで旧読取りを取消して一覧へ。tで種類選択、Ctrl+Rで旧読取りを取り消して一覧を再取得 |
| 本文 | 上下・PageUp/Down・Home/Endで縦、左右で横。出所・相対pathとSHA版を確認。Escで同じ一覧へ、tで種類選択、Ctrl+Rで一覧再取得 |
| 失敗・失効 | 直前の操作と理由を表示。所有/期限の失効では一覧・選択・本文を破棄。Escで一覧を保持していれば一覧へ、無ければ端末へ。Ctrl+Rまたはtで明示再取得・再選択 |

- 全画面で `Ctrl+B q` は既存の通常終了。入力欄では文字のt、p、qや / を文字として扱う。項目を選び直すだけではHTTPを送らない。フィルター適用時は存在する選択IDを保持し、無ければ初行。移動とresizeで選択をビューポートに収める。Enterは最後に描画した有効選択に対してだけ確定する。
- 一覧は規約/スキル、出所role（projectは現在または親の段数）、相対path、名前/説明、補完/非標準名の印を表示。同名でも行IDを区別する。partialと診断、除かれた重複数を見せる。長い値はセル幅で収め、選択の詳細を別行に出す。狭幅では選択確定を止め、resize・Escを案内する。
- 入力欄には一行の文字として有効なUTF-8/貼付だけを予算内で受け付ける。貼付中の改行や制御文字、長すぎる入力は確定操作へ変換しない。分割UTF-8を境界で壊さない。画面・入力フォーカスが切り替わる時は残りの同一read、部分paste/UTF-8、mouse/wheelを既存の隔離機構で破棄し、背後PTYや次の状態へ渡さない。
- `frame_named` と既存のセル幅・制御文字/Bidi安全化を使う。本文は原文を保持する読取専用の `Editor` 相当の一件として持ち、CRLF/TAB・幅はレンダリングで扱う。外部pagerやエディタを起動しない。パス欄へ資料名を確定した場合も読取りだけを要求する。

## 画面・要求の所有と現在性

- 画面の所有は通常session/authのscope、workspace/tab/pane/run、設定PJと `project_generation`、元管理WSの実 `connection_id` とローカル `connection_epoch`。現在の画面・kind・単調なintent世代を各問い合わせに固定する。認証文字列は通信Futureの内部だけに保持し、ログやDebugへ含めない。
- 一覧メタデータは画面内に一つ、本文は最大512 KiBを一件。読み取りjobは画面内で一つ。元の画面・意図を離れる時に世代を進め、保有reply/本文を解放し、`ReadJob`と同じDrop abortでFutureを取消す。本文から一覧へ戻る操作では有効な一覧を再利用する。永続下書き、記録、バックグラウンド採用は追加しない。
- 描画更新は画面・入力・要求結果・resize・所有・期限が変わった時に限る。keepalive/heartbeatは既存接続制御に使い、本文を複製したり、毎回描画したりしない。アイドル中にネットワークへ監視問い合わせを出さない。
- 期限は一覧要求開始のmonotonic時刻と、応答時に `expires_at` まで残ったUTC時間から一度だけ決める。 `min(request_start + 900000ms, received_instant + max(0, expires_at - received_utc))`。経過済みは採用せず、時計の巻戻しやreadで延長しない。待機中も満了を画面イベントとして処理し、一覧・本文を失効させる。
- 一覧・本文の各jobは下の順序を採用する。準備から相関・現在性の照合まで全体15秒。取消/期限切れ後の応答でUI状態を更新しない。

```mermaid
sequenceDiagram
    participant U as TUIの要求
    participant M as 既存管理API
    participant W as 通常参照HTTP
    U->>M: 元connectionとworkspaceでworkspace_catalog
    M-->>U: epoch、workspace、source_revision
    U->>M: 通常sessionでread_selection_state
    M-->>U: 現在Documentのworkspaceと設定PJ
    U->>W: 現在の所有を照合してinspect/readを1回送信
    W-->>U: 厳密な型で検査した応答
    U->>M: verify_git_runで元pane/runを照合
    U->>M: 同じ元connectionとworkspaceでworkspace_catalog
    M-->>U: epoch、workspace、source_revision
    U->>U: 前後stamp一致と現在の画面・所有・期限を照合
```

1. 元の実管理接続のgrantを検査する `workspace_catalog` を前後で使う。前stampの後で `read_selection_state` の現Documentに対象workspace/tab/paneが属し、PJが画面ownerと一致することを確認する。state_read用一時WSのIDを元接続と扱わない。各stamp取得後に保持するのはepoch/workspace/source_revisionの三つで、appsの候補・instance payloadはその場で解放する。
2. readの場合、送信前に同画面・kindのcatalogue/選択ID/path/元versionを固定し、期限を再確認する。共有DTOの応答相関に加え、本体だけ元versionを比較する。通常参照HTTPに管理接続IDを要求しない。 `verify_git_run` で捕捉したpane+runを確認した後、後stampのepoch/workspace/source_revisionが前stampと一致した場合だけ成功候補とする。
3. `source_revision` は全domainの単調な版。前後で増えていれば、その間にPJがA→B→Aに戻った場合や無関係なfocus/layout更新でも、その問い合わせの結果を捨てる。明示更新へ案内する。この前後比較は一つの問い合わせの寿命に限定し、アイドル期間をまたぐcatalogueの常時監視に使わない。
4. UIは受信したmetadataを順に観測し、元のowner/世代が変わったら一度失効させる。イベント処理と適用の境界では、jobが同じ画面・趣旨・kindに属し、現在のworkspace/tab/pane/run/PJ/project_generation/実接続/接続epochが一致し、期限内である時だけ成功候補を反映する。表示対象が変わった後に同じIDやPJが現れても旧jobは復活しない。
5. 実ファイルの変更検査はサーバーの読取り境界に従い、後stampはFSを再走査しない。ネットワーク越しの後stampと描画の間にも変更し得るため、到着した所有イベントで失効させる。常時最新または全ファイルの原子的snapshotを約束しない。

### 復帰とエラー

- 閉鎖時はjob/画面データと参照専用入力queueを先に破棄し、`local_workspace_restore` で元tabを接続し直す。元pane/runの一致を確認して最新描画のACKを待ち、以後の新しい入力だけを渡す。元run消失は通常の明示再選択へ渡す。物理切断から同じtabへ復帰しても旧画面の応答を継承しない。 Transport切断では既存の `local_workspace_recover` 相当のguard付きsame-tab接続とdisplay_tabを使い、閉じた旧connectionのpaused eventで復帰を妨げない。参照のcache/読取futureは先に破棄する。
- TUIの所有変化、前後stamp差、資格拒否、404/409の参照拒否、期限では旧候補と本文を無効化し、該当のPJや認証を確認して明示更新する案内を表示する。画面内で更新する時は現在のownerを取り直す。同じ復帰先を確認できないときは入力を保持せず端末選択へ戻る。
- POSTの有限codeは現行 `error_parts` と共通HTTP規則のstatus/code対で識別する。400/work_invalid、401/authentication_required、403/origin_or_host_rejected、404/work_not_found、405/method_not_allowed、409/work_stale|work_changed|work_unsupported、413/input_limit、429/work_busy、503/work_cancelled|work_io|work_internal|unavailable、504/work_timeout|deadline。認証・対象なし・変更/失効・利用不可・混雑・期限・読取り失敗を区別し、異常なstatus/code対、壊れたJSON、相関外、通信失敗は結果を確認できなかった扱い。CLIの最新らしさの追加推定もTUIの自動リトライも行わない。
- TUIのtransportは既存の有限HTTP exchangeを使う。現行 `workspace_post` の非files用エラー表は参照契約を列挙していないため、参照側では正しい表で処理する。既存workspace/error経路を変える場合も、files/configと参照の契約をそれぞれ保つ。生のエラー本文やURL、Cookie、絶対ホストパスは診断へ載せない。設定PJのパスを参照画面の見出しに出す場合は端末表示として安全化する。

| 信号 | TUIで示す内容と操作 |
| --- | --- |
| `authentication_required` / 通常アクセス拒否 | 通常認証を確認、画面内の旧一覧・本文を破棄 |
| `work_not_found` / `work_stale` / `work_changed` / `work_unsupported` | 現在の対象か資料を確認、明示更新と再選択。期限をUIで観測した場合は期限切れを明示 |
| `work_invalid` | 相対パスや選択を確認。ローカルで判明した入力不正は送信前に欄へ戻す |
| `work_busy` / `work_timeout` / `work_cancelled` / `work_io` / `work_internal` | 混雑・制限時間・取消・読取り不可の対応する有限表示。明示操作でやり直せる |
| DTO/相関/transport不成立 | 結果を確認できなかった旨と復帰操作。有効な同所有一覧からのreadであれば一覧へ戻れる |

## タスクへの分解と検証

| タスク | 対象と完了の目安 |
| --- | --- |
| T1 通常CLI | `crates/sodactl/src/{main,workspace,client,machines}.rs`、`workspace/reference.rs`、既存path依存。通常の別プロセスから成功、厳密reply・要求相関、エラーのstream/exit、中断時の無出力を確認する。認証/相関は独立taskcheck対象 |
| T2 通常TUI | `crates/tui/src/{input,input/extended,interactive,view}.rs`、`view/tab.rs`、`connection/`、参照画面。Signalsの専用queueとownership_testsの初期化、固定表示のControls無効化、post-run/stamp/UI適用ゲートとACK復帰を一つの経路で結ぶ。所有/入力の独立taskcheck対象 |
| T3 固定pair検証と手順 | 通常CLI・両通常実PTY入口で同じ私有fixtureを辿るsmoke。既存HTTP、PJ/files/Git、会話固定/メモ、質問入力の関連回帰、同一positive/負対照、正式smokeと手順/ヘルプを含める |

- 新CLIの実プロセスを私有HTTP fixtureで起動し、要求は妥当で応答だけが異なるworkspace/kindまたはcatalogue/item/pathと正しいSHAになる場合を確認する。不一致がstdout成功へ出る変異を対象検査に限って入れる。別に実responseを保留してSIGINTし、非成功・stdoutなし・一回だけの要求を観測する。
- TUIは製品の適用ゲートでscreen/intent/kind/PJ/接続/run/期限の不一致を個別に検査する。実PTYで遅延返信、PJのA→B→A、Esc・t・Ctrl+R、元runの描画・ACKと後続入力を観測する。gateを一つ外す負対照は、同じ開閉やserver側拒否だけで成功する構成を避け、該当gateの遅い結果の採用を露呈させる。通常の寿命/実ファイル交代の境界もサーバー基線と区別して再確認する。
- rootが固定されたsoda/sodactl正例binaryとSHAを変異前に保存し、既存release targetの `--release --locked` で変異と失敗（Rustの狙ったテストは101）を確認する。sourceのbytes/modeを復元し、同じ保存positiveを再実行する。固定システムroot実在時の停止、私有HOME/state/network/ports、実TTY/PTYと同じ通常sessionを保つ。実TTY描画と受付側のpane_ack・入力bytesを合否に使い、前提操作用WSの状態だけで画面反映を判定しない。負対照の生出力とsource復元の照合を記録する。
- タスクごとの検証・独立点検後にcommit/pushし、結合結果とcross、修正再レビュー、独立fresh final、コミット済み別worktree正式smoke、strictの後、rootが履歴を保ってmainへ統合・pushする。受入根拠を親台帳と進捗へ同期する。既存モジュールの責務と公開契約を用いるため、ここから3タスクに分解できる。

## 受け入れ基準との対応

- AC1: CLIの既存project getで確認した設定PJと明示UUID/kind、両通常TUIの実SessionDocumentのworkspace/PJと種類選択、私有PJあり/なしの通常セッションから一覧取得または有限の不可理由を確認する。
- AC2: 私有PJ/親PJ/userの同名候補・規約・スキル・付属資料と部分結果fixtureを使い、項目の出所/フラグ、元UTF-8/SHA、端末の安全化を観測する。fixtureのbytes/modeと実行印から無変更を確認する。
- AC3: 実PJ変更・解除・ABAとrun/接続交代、私有session失効、期限・実ファイル変更の組合せで再選択案内と古い採用の抑止を確認する。実時刻を待たない期限の境界は適用ロジックの試験時刻から供給する。
- AC4: 別CLIプロセスに相関外のreplyや認証/期限拒否、保留中にSIGINTを与えてstream/exitを確認する。TTYへEsc/t/Ctrl+Rを送って旧readの取消と遅延応答の抑止を観測する。
- AC5: 実私有ファイルに対し通常CLIのlist/read/read/listと両通常TUIの一覧→本体→資料→別種類/更新→端末を実行する。元runの描画/ACKと新規入力を受信側で確認し、関連回帰を実行する。
- AC6: コミット済み固定配布pair・私有namespaceをT3へ渡し、正例/負対照/復元、別worktree正式smoke、レビュー結果と手順および進捗台帳を照合する。
- AC-I1: 実外TTYのCtrl+B i、Esc、未取得/部分/拒否fixtureから現在のworkspace/PJ、取得中・一覧・本文・失敗の共通見出しのkind、出所と元端末への経路を観測する。
- AC-I2: 種類/候補/パスの明示キーとpaste・連結readの実fixtureから、Enterの確定、Escの取消、Ctrl+Rの更新を区別する。
- AC-I3: 日本語、長文、改行/TAB、複数ページの私有資料と実resizeを使い、絞り込み、画面内選択、縦横scroll、狭幅の操作を確認する。
- AC-I4: 実state/ws/runとオーバーレイの各フォーカス、元の描画/ACK、元run交代のfixtureから安全な復帰を確認する。
- AC-I5: 実外TTYのプレーン/CSI-u、連結キー、分割UTF-8/paste、mouse/wheelと保留したHTTP返信を使い、別画面や内PTYへの漏れを検出する。
