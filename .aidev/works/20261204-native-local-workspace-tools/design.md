# 仕様 — 通常TUIとCLIのローカルPJ作業

## 概要

Linuxの通常TUIに `Ctrl+B` → `w` のPJ・ファイル画面を、通常認証の `sodactl` に `workspace` コマンドを追加する。PJの確認・設定からファイルの探索・編集・保存結果の確認まで同じworkspaceを辿れる。通常TUIのGit読取りは既存の `Ctrl+B` → `G`、通常CLIは `workspace git` から行う。[要件](requirements.md) [決定D1–D5](decisions.md)

## 設計方針

- 通常HTTP、現行のJSON型、ファイルbroker、Git読取りを使う。PJ設定のみ実管理WSの接続IDとcatalog revisionを必要とする。保存先は読込時に発行された文書IDを使い、本文や相対パスから推測しない。
- TUIは通常端末の上に専用overlayを開く。編集の原文、表示、結果確認の記録を分離する。`Ctrl+S`で一度送出し、応答を失ったら同IDで`status`を照会する。次の保存は明示再読込と別の文書IDから始める。
- 扱う利用者経路はこのworkにまとめる。会話の作業先固定、SSHへの新しい設定・書込み、非Linux、固定pane/tab、グラフ内窓の入口、永続ビュー配置はD1と要件の対象外。

## 対象範囲

- `crates/sodactl/src/{main,client,machines,ws_client}.rs` と新規workspaceコマンド。`crates/management-client/src/lib.rs` に検証済みwelcome IDの保持/getter。応答検証は既存の型に寄せ、PJ制御に必要な部分だけ既存workspace crateに置く。
- `crates/tui/src/{connection,input,interactive,view}.rs`、`connection/{tab,git}.rs`、`view/tab.rs` の関連入口と、新規ローカルworkspace用transport・overlay・編集。TUIのPJ設定には必要に応じて既存 `sodashitsu-apps` crateを依存に追加する。通常TUIの復帰不能時の表示を `crates/server/src/bin/soda.rs` と合わせる。
- 利用手順、実PTY・CLIの隔離fixture、`scripts/smoke` の専用入口。既存Vue・Git・ファイル送信・質問を回帰確認する。見積りは本体18〜23ファイル、手順と検証を含め24〜30前後。新しいregistry依存、ファイルシステム実装、Git実装、認可拡張は不要。

## 依拠する既存の事実

- 通常workspace HTTPは作成、厳格な `Edit`、状態を提供する。`Edit::CloseWorkspace` は存在し、PTYのstopが先行してBusyとなり得る。`crates/server/src/runtime/http.rs::{state,create_workspace,workspace_operation}`、`crates/domain/src/operations.rs::Edit`、`crates/server/src/runtime/panes/topology.rs::apply_change_inner`。[F1、A2](research.md) [P17–P18](primary-notes.md)
- app catalog/change/operationは同sessionのgrantを検査する。`Socket::from_websocket` は現状welcome IDを検証して捨てる。`wait_closed_observe` は状態通知とPingを処理する。TUIは実IDを既に保持する。`crates/server/src/runtime/http/apps.rs::{viewer,catalog,change,operation}`、`crates/management-client/src/lib.rs::{from_websocket,wait_closed_observe}`、`crates/tui/src/connection/tab.rs::management_connection_id`。[F2–F3、A1–A3](research.md) [P8、P11、P13、P16](primary-notes.md)
- 通常ファイルのscopeはPJ epochと実体に束縛され、所有sessionと文書を検査する。保存の受理後はbrokerが持ち、statusは現PJから独立する。`crates/workspace-files/src/{requests,replies,status,limits}.rs`、`crates/server/src/runtime/files/{mod,scope,write}.rs::{status,with_binding,save_before}`。[F4–F5](research.md) [P5–P7、P15](primary-notes.md)
- 通常TUIは `run_workspace_tab` から入り、既存Gitはrun照合・pause・再接続・描画ACKを行う。既存の自動再接続は開いたoverlayを許可しない。decoderはpaste終端候補の不一致byteをpayloadへ戻す。`crates/tui/src/view.rs::run_target`、`view/tab.rs::{pause_for_overlay,paused_overlay_event,can_reconnect,display_tab}`、`connection/git.rs::verify_git_run`、`input.rs::Paste`。[F6–F9、A3–A5](research.md) [P10–P12、P19–P20](primary-notes.md)
- 固定TSのビューの階層・行編集と、現行Vueの初期「編集を続ける」・保存試行と結果確認を参照する。`web/src/file-operations.ts::FileOperations`、`web/src/components/WorkspaceFiles.vue::{ask,keyboard,check}`。[P1–P4](primary-notes.md)

## インターフェースとデータ構造

### CLI

全行に `sodactl workspace` を前置し、`--url URL [--ca-file ABS]` を指定する。`WS`、`ID`、`OP`は既存型で検証した完全な正規UUID。`ABS`はサーバー側で解釈するLinux絶対パス。相対パスの欠省は一覧・検索のPJルートだけとする。重複・未知flag、無関係な対象指定、無効な値は送出前に拒否する。

| コマンド | 入力と成功JSONの主要フィールド |
| --- | --- |
| `list` | 現session stateから`workspaces`（`workspace_id,label,project_dir`の配列）と`focused_workspace_id`（有効なfocusがなければ`null`） |
| `create --cwd ABS --shell ABS` | 指定cwdとshell。`workspace_id,tab_id,pane_id` |
| `rename --workspace WS --label LABEL` | 指定IDと新しいラベル。`workspace_id,updated` |
| `close --workspace WS --confirm WS` | 2つの完全IDが同じ時のみ実行。`workspace_id,closed` |
| `project get --workspace WS` | 指定workspaceの現`workspace_id,project_dir`。未設定は`null` |
| `project set --workspace WS --path ABS` / `project clear --workspace WS` | `workspace_id,project_dir,changed,operation_id,operation`。現在値が同じため送信を省いた場合は`changed:false,operation_id:null,operation:null` |
| `project operation --operation-id OP` | `operation`に指定IDのconfig journal recordとdecode済みの内側結果。現在のworkspace/PJを推測して追加しない |
| `file scope --workspace WS` | `scope`に検証済み`ScopeReply` |
| `file list --workspace WS [--path REL]` | `scope`と`result`（`ListReply`） |
| `file read --workspace WS --path REL` | `scope`と`result`（`ReadReply`。文書ID、本文、版、書込み可否、有効期限） |
| `file search --workspace WS --query TEXT --mode name\|text [--path REL] [--case-sensitive]` | `scope`と`result`（`SearchReply`。本文検索では行と抜粋）。欠省時は大小区別なし |
| `file save --document-id ID < UTF8` / `file status --document-id ID` | `document_id,phase,result`。`result`は既知の`WriteStatus`。保存の本文はstdinを最大512KiB+1まで読み、UTF-8と上限を検証して送る |
| `git status\|history --workspace WS` | 既存Git応答をversionとworkspace照合後にJSONで返す |
| `git show --workspace WS --commit HEX [--path REL]` / `git diff --workspace WS [--staged] [--path REL]` | commit差分、またはunstaged（`--staged`でstaged）。既存Git応答をversion・対象workspace・commit/modeと型が提供する整合条件で検証し、指定pathは捕捉した要求へ束縛してJSONで返す |

- `file save/status` は `--workspace`、`--path` を受け取らない。読込JSONの`scope`と`result.document_id`で発行元を辿る。保存/照会は文書IDを送る。返却された相対pathを表示し、現在のPJへ結び付けない。scope IDを別コマンドから上書きする入口は設けない。
- 成功または照会できた記録はstdoutに1行のJSON。`file save` の検証済みreceiptは、`saved`なら `phase:"saved"` で終了0、`queued`/`writing`/`committed`なら `phase:"accepted"` で終了0とする。`failed`/`cancelled` は `phase:"rejected"`、ただしeffectが`replaced`か`cleanup_incomplete:true`なら `phase:"partial"` とする。`unknown` は `phase:"unknown"`。これら三つの終端失敗はstderrに文書IDと完全なreceiptを含めて終了1とする。`file status` は有効な全stateを `phase:"observed"` としてstdoutに返し、終了0とする。入力不正2、認証失効/拒否3、その他の失敗・結果不明1。
- エラーはstderrに1行のJSON。既存`error:{name,message}`に操作固有の `phase`（`not_sent`、`rejected`、`partial`、`pending`、`unknown`）、利用可能な `code`、`workspace_id` / `operation_id` / `document_id`、既知の `result`（`receipt`、`operation`、`observed`の該当欄を含むオブジェクト）を付ける。stdoutは空。送出前に固定したIDはエラー経路でも出す。`close`のBusyは`partial`として状態再確認を案内する。PJ変更のjournal済み成功と最新状態の不一致は`partial`として両方を報告する。読取りの拒否は名前付き理由を返す。

### TUIの状態

| 所有者 | 保持するもの |
| --- | --- |
| 開いているoverlay | 1つの画面と入力generation、選択中のworkspace/tab、ローカル接続realmと物理epoch、管理接続ID、元pane/run、PJ値と`project_generation`。最大1つの読取りとその要求generation、scope/一覧/検索表示 |
| 通常TUIの実行中に持つdraft | 最大1文書の原文と編集本文（各512KiB）、編集revision、cursor byte位置と表示位置、元対象のラベル/ID/path、writable/version/期限、試行済みの印。authorityは現overlayの有効なowner・scopeと照合可能な間のみ有効 |
| 同じTUI実行に保持する保存記録 | 最新の1件。記録generation、送出前の文書ID・元workspace/PJ/path・owner/leaseの識別値、送出時の編集revisionと本文hash、`not_sent`/`submitting`/`known`/`unknown`、最後に検証したreceipt。本文と接続grantを持たない |
| 同じTUI実行に保持するPJ操作記録 | 最大1件。記録generation、operation ID、元workspace/tab/run/物理接続の識別値と変更意図、最新のjournalと確認状況。旧接続grantを保持せず、照会に現在の同一ローカル認証ownerの接続を用いる |

## 振る舞いの詳細

### 通常HTTP・PJ設定

1. CLIは既存 `client::server/http` と `machines::Server` で認証し、Host/Origin/TLS/CAとredirect・ネットワーク再試行の既存条件を維持する。通常TUIは選ばれたローカルEndpointで同じ通常HTTPを用いる。認証cookieや本文をエラー診断へ混ぜない。必要な時だけ管理WSを使う。
2. 作成は `POST /api/v1/workspaces` の`{cwd,shell}`で201。改名/終了は `POST /api/v1/workspace-operations` の `rename_workspace` / `close_workspace`で200。応答の正確な形とID/booleansを検証する。書込み要求の応答が欠落した時は状態一覧で観測する。作成結果のUUIDを推測せず、どの書込みも自動で繰り返さない。
3. `project get` は `GET /api/v1/state` の検証済みsession documentから対象行を返す。設定・解除は明示された値と直近の確認済み現在値が等しければ、その観測を `changed:false` で返す。差があれば実管理WSを開く（TUIは既存tab管理WS）。CLIは検証済みwelcome IDを保持し、`wait_closed_observe` をHTTP処理全体と並行実行する。状態・Pingを処理し、接続喪失時には古いgrantで次の送信へ進まない。
4. `POST /api/v1/apps/catalog` を指定workspaceで取得。catalogのcanonical epoch、`workspace_id`、`SourceRevision`を確認する。`operation_id` を新規UUIDで確保し、`expected_revision`にそのrevision、`change.kind=set_project`、`workspace_id`と絶対`project_dir`（解除は`null`）を入れ `ConfigRequest` で検証する。`Soda-Connection-Id`を付けて `POST /api/v1/apps/change` を一度送信する。catalogからchangeまで対象/物理接続が替わった場合は送出前に拒否する。
5. changeは202、`POST /api/v1/apps/operation` は同IDで200。要求はcatalog/operationで1024B、changeで16KiB。応答はcatalog 512KiB、operation/change 512KiB+4096B、内側result 256KiBまでを既存のnative JSON読取と深さ・node予算で検証する。外側のoperation ID、domain=`config`、status/effect/delivery/cleanup/errorの整合と `result_json` を検証する。queued/runningは未確定。明示的な操作中は200ms間隔・操作開始から15秒まで同IDだけを照会できる。期限後は既知の未終端なら`pending`、初回記録が得られなければ`unknown`としてIDを返す。
6. 設定・解除の完了はjournalの`succeeded`、`effect=applied`、`cleanup_incomplete=false`、内側の`published=true`・正の`source_revision`・`outcome.updated`（boolean）と、同じworkspaceの最新session stateが希望値と一致することを確認する。`updated:false`は希望値が最新stateと一致する場合に同値結果として扱う。照会コマンドはconfig journalをそのまま観測した結果として出す。stale revisionやworkspace消滅は再確認を促し、新しいrevisionで自動再送しない。
7. TUIのPJ操作は送出直前まで旧PJ値と`project_generation`を含むowner全体を照合する。送出後のjournalはoperation ID・`config` domain・PJ操作記録generationが一致する記録へ反映する。現画面への採用はこの記録更新から分け、元の物理管理接続・認証owner・realm・workspace/tab/pane/runが同じで、最新のsession stateのPJが希望値に一致することを確認する。自らの変更で進んだ`project_generation`をjournal受理の拒否条件にせず、そのMetadataChangedでも旧file scope・draftの保存権限・読取りを退役させる。自動採用の候補には、送出後に最初に観測した希望PJのgenerationを一度だけ記録し、後続のPJ遷移やowner失効を観測したら候補を退役する。最新stateの確認後に同epoch/同workspaceのcatalogを読み、そのsource_revisionが成功journal内のsource_revisionと等しいこと、候補generationが現在も一致することを確認する。別publicationや確認不能では記録だけを更新し、現PJの明示再確認まで自動採用しない。受信済みイベントを先に処理し、採用を認めた時だけ新PJのscopeから操作を始める。別ownerへの旧操作結果は表示専用。未解決のPJ操作がある間は新たな設定を開始せず、照会か確認付きのローカル記録取り下げを選ぶ。

### ファイルとGit

- ファイルは `/api/v1/files/{scope,list,read,search,save,status}` のPOST。`workspace-files` の `new/encode/parse`、既存のリクエストごとの有界bodyと `application/json` を使う。scopeはworkspaceと既知ならPJも照合する。通常CLIではルート以外のpath・query・modeは明示入力。TUIでは選択した一覧項目または検索hitのpathを型へ渡し、現在のフォルダ/一致行を表示する。`ListReply.path` と `ReadReply.path` の一致、ReadReply本文hashを検証する。空の一覧や`limited/skipped`を表示し、結果なしと打ち切りを区別する。
- 上限は既存定数のまま。本文512KiB、通常要求/小応答16KiB、large 3MiB+16KiB、一覧2000件/名前128KiB、検索100件/訪問5000/深さ24。scopeと文書は最大15分。表示上の期限情報はヒントとし、実体・版・期限・ownerの可否はサーバーに従う。read系は取消可能で、writeはクライアントの画面寿命から独立した受理後の処理を持つ。
- Gitは `git-status`、`git-history` がworkspace ID、`git-commit-diff` と `git-worktree-diff` が現行DTOを使う。返信はversion=1とworkspace一致、commit IDまたはmodeの一致、既存型が提供する整合条件とサイズで検証する。commit差分の返信にpath echoはないため、pathは型付き要求と要求generationへ束縛し、存在しないechoを検査または補完しない。通常TUI既存の `G` とremote Git capabilityの処理は同じ導線で回帰確認する。

### TUI画面とキー

ヘッダーにworkspace名とID、PJパスまたは未設定、現在の相対path/一致行を表示する。フッターにその画面で使えるキーと処理/省略/拒否の短い表示を置き、編集と保存待機中にも `Ctrl+R` で記録へ進めることを示す。上限で切り詰めたIDは結果詳細で全文を確認できる。

| 画面 | キーと遷移 |
| --- | --- |
| 通常workspaceの端末 | `Ctrl+B` → `w` で開く。PJ設定済みならルート一覧、未設定ならPJ画面。ローカル通常入口の条件外では開かず、対象外とわかる短い案内を出す |
| PJ | `s`で絶対パス入力、`u`で解除確認。入力`Enter`はプレビューと確認、`Esc`は戻る。確認は「戻る」を初期選択。確定した希望値だけ送る。`Enter`で現在PJの一覧、`Esc`で親画面または端末へ戻る |
| 一覧/検索結果 | `↑↓`、`PgUp/PgDn`で選択移動、`Enter`でフォルダへ移るかファイルを開く。検索hitでは一致行を可視化。`Backspace`で親フォルダ、`o`でPJルートからの相対パス入力、`/`で文字列検索、`p`でPJ、`Esc`で検索元・親画面・端末へ順に戻る |
| 検索 / パス入力 | 検索は単一行入力中に `Ctrl+N` で名前/本文、`Ctrl+T` で大小区別切替。`Enter`で検索または読込、`Esc`で取消。既存フォーム用の有界1行入力を利用できる |
| 閲覧 | `↑↓←→、PgUp/PgDn、Home/End`でスクロール、`e`で書込み可能な文書を編集、`R`で同パスを明示再読込、`Esc`で遷移元へ |
| 編集 | 文字・矢印・`Home/End`・`PgUp/PgDn`・`Backspace/Delete`・`Enter`・`Tab`・bracketed paste。`Ctrl+S`で明示保存。`Esc`で未保存なら破棄確認、保存済みなら閲覧へ |
| 破棄/終了確認 | 初期「編集を続ける」。`←→`で選び`Enter`で決定、`Esc`で続行。破棄を選んだ時だけ元本文へ戻す。`Ctrl+B` → `q`で未保存の時もこの確認を通す |
| 記録 | PJ・ファイル画面のどの状態からも`Ctrl+R`で開く。draft・cursor・直前の安定した戻り先を保持し、未確定の確認は取り消す。一覧/検索/読込の待機は取消してloadingを解き、待機画面を戻り先にしない。`↑↓`で保存/PJ操作を選び、`r`で既知IDを照会、`f`でローカル記録を忘れる確認。現HTTP待機中は閲覧だけでき、待機を終えてから照会や記録の破棄ができる。`Esc`で有効な元画面へ戻る。退避したdraftは元対象付きで表示し、`d`で破棄確認へ進む |

- 新overlayは独自のキー/状態を持つ。`Ctrl+B` → `q`のキーボード終了要求を受けた時にdirtyなら確認に置き換える。シグナルは待たず退避可能な結果IDを終了報告へ出す。押下と同じreadの後続byteを確認に渡さない。
- 読取待機から記録へ移る時はそのHTTP futureと要求generationを退役し、最後に描画済みの同ownerのPJ/一覧/閲覧/編集画面を戻り先にする。読取結果を自動で取り直さず、Escはその安定画面へ戻す。ownerも失効していれば対象変更の画面へ戻す。送出済みsave/PJ操作のHTTPと記録はこのread取消と別に扱い、記録ID・generationで結果を受ける。
- 最初の描画前と画面遷移のたびに既存decoder/Interactiveの入力境界を設定する。開く、確認に入る、確定、`Ctrl+R`と記録からの復帰、閉じる、owner invalidationで物理read残りと未解決prefix・paste等を隔離する。viewport更新時も旧フレームのmouse/wheelは破棄する。既存のsource file転送が編集中なら先に既存のEsc/送信操作で抜ける。別経路から転送の終了・報告待ちと重なった場合は、既存の取消/結果通知と入力ACKの退役を通ってから新overlayを開始する。`f`、`G`、質問等の既存入口はそのまま維持する。

### UTF-8編集と一回の保存

- 編集本文はUTF-8 `String` と文字境界のbyte cursorで持つ。LFとCRLFを改行として扱い、CRLFの間にはcursorを置かない。Backspace/DeleteでCRLFをまたぐ時は2byteを一単位とする。単独CRは原文では制御文字として扱う。新規Enterは原文中の先頭の改行がCRLFならCRLF、LFまたは改行なしならLFを挿入する。既存混在改行、TAB、末尾改行、未編集区間のbytesは維持する。EnterとTabを端末実行やフォーカス移動に流さない。
- 上下は希望表示列を維持し、Tab幅は4列境界、Unicodeは既存の`unicode-width`でセルを計算する。左右/削除はUTF-8 code point差分で、CRLFだけを特別扱いする。縦横viewportはcursorが見えるよう調整し、Pageは可視本文行数ぶん移動する。制御文字と双方向表示制御は表示時に可視置換し、行区切りとTABのみ表示器自身が扱う。UTF-8や複数セル文字の途中を表示切断しない。狭すぎる時は本体描画を止め、対象・リサイズ/Escの案内を表示し、編集を保持する。
- bracketed pasteは分割readを既存decoderで集め、有効なUTF-8を一回の挿入として扱う。生のタブ・混在改行を保持する。新overlayだけに512KiBのpaste上限を設定し、確定時に現在の本文との合計をチェックする。上限・不正UTF-8は全挿入を拒否して入力案内を出す。コマンド用の変更キーをpayloadとして解釈しない。
- `Ctrl+S` はdirty/writable/unattemptedかつ現ownerの文書に限る。送出本文の `Version::of` のhashと編集revision、文書ID、元のowner/leaseを記録し、送出前に試行済みとする。HTTPへ渡す前に中止したことが確実な時だけ`not_sent`として試行済みを解除できる。HTTPへ渡したら`submitting`。切断・時間切れ・未確認の失敗応答は`unknown`。未解決の間（submitting、queued/writing/committed、unknown）は本文編集を凍結する。`Ctrl+R`はdraft・cursorを保って記録画面を開く。閉鎖でHTTP待機を打ち切ってもbroker受理後の処理は続くため、同IDを記録に残す。
- `SaveRequest`と`StatusRequest`のreceiptは`WriteStatus::parse`を使用し、ID、元path（既知の場合）、saved時の送出hash（既知の場合）を照合する。保存応答でidleは受理確認にならない。照会のidleは観測として表示できるが、失った初回POSTが未実行と断定しない。queued→writing→committed→終端の前進は省略可、観測済みの状態を後退させず、終端の矛盾した更新は受け付けない。state・effect・cleanup・errorを個別表示し、failedで置換済みの可能性も表示する。
- 検証済みのsavedは保存記録のIDとgenerationが一致すれば、元ownerが退役済みでもその記録だけを更新する。dirtyを解消するには、現owner・文書ID・有効なscope/leaseが送出時と一致し、現在の編集revisionが送出時と同じで、現在の全文のhashが送出本文と同じことをすべて確認する。一つでも違えば、記録は表示できるが現在の編集本文やdirtyには触れない。
- `status` だけを再送できる。照会失敗/期限切れでも最後に検証した記録と不明状態を維持する。未解決の間は別保存を始めない。HTTP待機が終わった後に照会または確認付き「ローカル記録を忘れる」を選ぶ。忘れる操作は新しい明示再読込を許すだけで、試行済みの文書を編集・保存可能に戻さず、サーバー処理には作用しない。次の編集可能な保存には、現ownerのscopeで同pathを明示再読込して異なる文書IDを取得する。退役したdirty draftは元対象の記録からのみ閲覧できる。別文書の編集には明示破棄を求め、現在の文書への自動適用と旧IDの再送は行わない。

### 所有の変化と端末復帰

- 通常入口かつローカルrealm、接続settled、管理/質問/転送/入力ACKの遷移待ちが無い時に開始する。`pause_for_overlay`で背後入力とprojectionを止める。元のpane/runが読める状態を記録する。画面表示中は既存 `paused_overlay_event` で状態変更、heartbeat、resize、質問等を処理する。HTTP応答より先に処理済みのキー・owner変化を適用する。
- ファイルの読取・保存とPJ変更の送出直前に元workspace/tab/realm/物理epoch・対象runとPJ generationを検査する。runの照合は現行Gitのローカルstatus確認を再利用する。読取の応答適用前にも同じowner値、要求generation、期待scope/パス、overlayの入力generationを照合する。送出後のPJ操作または保存はまず元の記録を照合し、現画面への反映は各操作で定めた別の条件を使う。
- PJ・run・workspace・scope/lease・物理epoch・認証などの失効を観測したら、開いている確認、相対パス/検索入力、未確定のキーボード終了意図を取り消す。旧読取と未送出処理を中止し、送出済み記録は元IDで保つ。旧dirty draftは元対象の表示用に退避し、保存可能な入力権限を外す。新しい入力generationで対象変更の画面を描き直し、古いEnterやpasteを受け付けない。終了には新たな明示キーが必要。Signalはこの確認を待たず、既知IDを報告して終了する。
- 閉鎖時は入力・読み込み・戻し先のレイアウトを退役させ、元ローカルrealm/認証で元tabの新しい接続を取得する。既存の描画・ACKが完了した同pane/runでのみ通常入力を再開する。元runが消えた場合は同tabの安全なpane再選択へ進め、選択・描画・ACKを待つ。認証失効・元tab消滅・再接続不能なら他realmや新runへ入力を渡さず、既知IDと対象を付けた終了報告を出す。
- 画面中のWS切断は通常の`can_reconnect`任せにしない。overlayと入力を明示退役し、dirty draftを旧対象の表示用として保持、待機中の保存/PJ操作を元ID付きの不明または既知非終端として保存する。通常Transport切断で元ローカルtabへ新規接続できる状況に限って、既存の有界復帰手続を一度起動する。復帰不能なら終了する。復帰後に同じ認証ownerが有効なら `Ctrl+B` → `w` → `Ctrl+R` で記録を開ける。TUI実行自体が終わる場合はIDと照会構文を通常stderrに出し、元の終了理由/終了コードを保持する。照会できるのは元認証sessionと追跡が有効な間であり、新たなログインsessionへ照会権限を引き継がない。原文や秘密は終了報告へ出さない。

## ドメイン固有の考慮と異常系

- PJ境界、リンク、Git管理領域、差し替え、エージェント実行中の権限は既存サーバー判定に委ねる。有限bodyとresponse型の検証に失敗した場合は観測を採用せず、書込みが送出済みなら不明のIDを維持する。権限・入力・既存PJ/版の明示拒否はstatusとエラーcodeの既知の組で判定し、サーバー内部失敗やネットワーク切断で処理の効果が確定しない場合は不明とする。終了時のBusyは既述の部分効果を考慮する。確定拒否・不明・受理中・端末側確認不能の各案内から、再読込・元ID照会・状態一覧のいずれが可能か分かるようにする。
- 実行はprivate HOME/state/port/namespaceと既存release target。再現性のある状態・入力・HTTP型の単体試験、実配布pairの通常両入口・Git・CLI・Vueの実経路、変更行の実負対照と同じ保存済み正例の再通過、コミット済み別worktreeの `./scripts/aidev smoke` 専用入口、独立最終reviewを計画する。変更前の固定pairは前workの受入v9参照を使える。[調査A6](research.md)
- 新しいworkspaceクライアント、管理IDとHTTPの所有、TUI input/overlay/結果寿命のインターフェースを導入する。これらの境界と依存順はarchitecture工程で明示し、tasksで責務を分ける。

## 受け入れ基準との対応

- AC1: 実PTYの通常両入口の `Ctrl+B` → `w`、同じ通常サーバーへログインしたCLIの完全workspace IDと明示絶対パスを入力にする。設定/変更/解除、stale revision拒否、再起動、CLI作成/改名/確認付き終了と一覧を検証する。
- AC2: 隔離PJに複数階層、同名別PJ、名前/本文一致、拒否対象、上限に達するfixtureを用意する。TUIの一覧選択・明示相対パス/検索入力と、CLIが指定workspaceから取得したscopeと出力文書IDを照合する。該当行・大小区別・省略を確認する。
- AC3: 配布pairでCRLF/LF混在、タブ、全角を含む実ファイルを読む。TUIのキー/貼付とCLI stdin・read出力の文書IDを使い、無編集byte一致、変更後byte一致、外部更新/差し替え/期限/非対応の拒否を検証する。
- AC4: 実保存の初回応答を失うfixtureと、有効な同じ認証sessionの既知文書IDを使う。TUI編集中の`Ctrl+R`、画面閉鎖/再接続やCLI失敗JSONからIDを取得し、statusだけの再照会とstate/effect/cleanupを確認する。PJ変更・元認証失効後の結果/権限分離、遅いsavedで編集状態を変えずに結果を追跡できること、明示再読込を検証する。
- AC5: 遅延HTTP、未保存編集、確認中のEnterに対し、別run/PID、PJの変更とABA、workspace/realm/物理接続/認証の交代を隔離fixtureで発生させる。旧確認/入力の破棄、元IDの結果と旧対象付きdraftの保持、元runへの復帰または安全な再選択を確認する。
- AC6: 実Git repo、完全workspace ID、実commitとstaged/unstaged pathをCLIへ入力する。四読取りと通常TLS・Host・Origin/認証の境界、定形応答・終了コード、担当用 `work` 経路の回帰を検証する。
- AC7: 実配布 `soda`/`sodactl`、private state/port、実PTYとGit、既存のserved Vueブラウザfixtureを入力にする。通常両入口と既存Git/送信/質問/入力を確認し、実負対照、同じ正例の再通過、別worktreeの正式smokeと新しい独立最終reviewの証拠を残す。
- AC-I1: 実TTYキー `Ctrl+B` → `w`、`Esc` とdirty draftを入力にし、ヘッダー/キー案内、階層戻り、初期「編集を続ける」、端末復帰を確認する。
- AC-I2: 実TTYのPJの絶対パスと解除確認、編集のEnter/`Ctrl+S`、確認中の取消キーを入力にし、確定時だけ変更が起きることとPTYへ実行が渡らないことを確認する。
- AC-I3: 実TTYの矢印/ページ、長行/多行/全角、分割paste、外側TTYのリサイズを入力にし、カーソル可視性とキーボードだけの一連の操作を確認する。
- AC-I4: 実PTYで元run/PIDとACK前後を観測し、結果照会・未保存確認が背後のfocusを変えず、新描画ACK後の元runだけが新しい通常入力を受けることを確認する。
- AC-I5: 開閉/確定と同じreadの末尾、分割paste/UTF-8/escape、mouse/wheel、遅いHTTPを実TTY/fixtureへ入力し、背後PTYと新しい画面で漏れが無いこと、既存の送信/Git/質問のキーが引き続き動くことを確認する。
