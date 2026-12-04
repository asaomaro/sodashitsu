# 構造設計 — 通常TUIとCLIのローカルPJ作業

## アーキテクチャ概要

通常CLIと通常TUIは、各自の認証付きHTTP接続から現行APIを使う。PJ設定の要求・応答型は既存の `sodashitsu-apps`、ファイル値と要求・応答型は `sodashitsu-workspace-files` に置く。型の検証と送信可否の判定は別の責務とし、サーバーが既存のsession・PJ binding・leaseを検査する。[仕様](design.md) [調査A1–A6](research.md) [決定D3–D7](decisions.md)

```mermaid
flowchart LR
    CLI["sodactl workspace"] --> Reqwest["通常CLI HTTP"]
    CLI --> Socket["管理Socketとwelcome ID"]
    TUI["通常TUIのPJ・ファイル画面"] --> Viewer["tab Viewer／入力・復帰"]
    TUI --> Local["通常ローカルHTTP"]
    Viewer --> TabWS["tab管理WSとwelcome ID"]
    CLI --> Core["apps / workspace-files / domain / protocol"]
    TUI --> Core
    Local --> HTTP["既存の通常API"]
    Reqwest --> HTTP
    Socket -. "同sessionの接続ID" .-> Reqwest
    TabWS -. "同sessionの接続ID" .-> Local
    HTTP --> Server["既存の認可・journal・ファイルbroker・Git"]
```

## コンポーネントと変更箇所

| 担当 | ファイル候補 | 責務 |
| --- | --- | --- |
| PJ設定の共有型と管理ID | `crates/apps/src/{lib,project_reply}.rs`、`crates/management-client/src/lib.rs` | 共有のcatalog部分型とconfig応答の検証。管理Socketは `from_websocket` で検証したwelcomeの実IDを型付きで保持し、読取り専用getterを提供する |
| 通常CLIとPJ管理 | `crates/sodactl/src/{main,workspace}.rs`、`workspace/project.rs` | `main` はusageと専用dispatch。 `workspace.rs` は厳格な引数・結果出力・通常HTTP・workspace list/create/rename/close。 `project.rs` はget/set/clear/operationとlive WSを持つ。同じcrateの `client`、`machines::Server`、`ws_client::Socket` に依存し、既存入口で足りる箇所はそのまま呼ぶ |
| CLIのファイルとGit | `crates/sodactl/src/workspace/{files,git}.rs` | ファイル6操作とGit四読取り。引数・要求・期待応答の組を各操作が保持する。 `workspace.rs` はT2でこの2モジュールをdispatchに接続する |
| TUIのローカルHTTP | `crates/tui/src/connection.rs`、`connection/local_workspace.rs` | `Endpoint::request/connect_http` の通常ローカル接続から有限request/responseを運ぶ。型付きのPJ・scope・一覧・検索・読込・保存・照会の境界とエラー変換を持つ。実行中のowner確認には `connection/git.rs::verify_git_run` を使う |
| TUIのPJ・ファイル画面 | `crates/tui/src/view/tab.rs`、`view/tab/local_workspace.rs`、`view/tab/local_workspace/{editor,render}.rs` | `Signals` の `WorkspacePersistent` がTUI実行期間のdraft/記録を所有し、ViewerやControlsの置換で移送する。 `Viewer` は接続とpause/復帰、controllerは開画面・確認・進行中のHTTPを所有する。editorは原文・編集・cursor、renderは安全化した表示とキー案内を担当する |
| TUIの入力と出口 | `crates/tui/src/{input,interactive,view}.rs`、必要なextended keyの `input/extended.rs`、`crates/server/src/bin/soda.rs` | decoder/Interactive/Viewerの入力隔離、元の終了理由を保持する型付き報告とstderr。通常両入口は既存 `soda/launch.rs` から `run_workspace_tab` に入る |

TUIの `Cargo.toml` とルート `Cargo.lock` はTUI担当が所有し、既存workspaceの `sodashitsu-apps` を依存に足す。CLIには既にappsとworkspace-filesがある。既存のGit TUIの通信・remote capability、担当用CLI、Vueは回帰検証の対象とする。

通常のファイル要求はsession cookieを用いる。PJのcatalog/change/operationだけがそれに加えて生きた管理接続の `Soda-Connection-Id` を必要とする。TUIは `TabConnection::management_connection_id` と既存の `project_generation` を取り込み、接続を新設してPJ設定の並行権限を持たせる必要はない。

## インターフェースとデータモデル

### PJ設定と通常CLI

- 共有型の候補は `ProjectCatalogRef::parse(bytes, workspace_id)` と `ConfigOperationReply::parse(bytes, operation_id)`。前者は有限JSONのcatalog envelope、配列の形とcanonical epoch・対象workspace・`SourceRevision` を検証し、変更に必要な値を返す。後者はconfig domain、ID、status/effect/delivery/cleanup/errorの整合と有限の内側JSONを検証して構造化する。既知のSetProjectの完了判定には `published/source_revision/outcome.updated` の型付き投影を使い、任意の既知config IDの照会は妥当なjournalと内側JSONを返す。
- 共有型は `apps::{ConfigRequest,SourceRevision,Id,limits}` と `protocol::json` の厳格なparseと予算を再利用する。catalog、change/operation、内側結果は仕様どおり別々の上限とする。connection ID・cookie・HTTP client・変更の採用判定はCLI/TUI側に残す。
- `workspace.rs` は一つのコマンドを検証済み引数へ収め、`client::server`、`machines::Server::connect/request`、`client::{json_response,response_bytes}` と `SessionDocument::parse` を使う。status/content type/body上限を操作ごとに固定する。既存のURL・CA・送信ポリシーを使い、作成・改名・終了の応答欠落時は一覧観測、closeのBusyは部分効果として報告する。
- workspace専用のエラー型は既存 `Failure` のname/message/終了コードを取り込み、型付きphase・既知ID・既知receipt/journal/観測を足す。専用dispatchで成功/照会をstdout、失敗をstderrへ一行で出力し、他コマンドの `Failure` の作り方に波及させない。mutationは最初のHTTP引渡し前にIDを固定し、確定拒否、部分効果、pending、結果不明を区別する。
- `project.rs` は基準stateを確認し、変更が要る時だけ同じ `Server` でWSを開く。 `ws_client::Socket` の既存Derefで実welcome IDを取得し、同じ物理Socketの `wait_closed_observe` を有界HTTPの進行と並行にpollする。状態通知とPingを処理し、切断を観測したgrantで次の要求へ進まない。catalogからchangeは一回、照会は同じIDだけを15秒の操作期限内で行う。既知journalと最新stateの両方が揃って初めて変更を完了扱いにする。CLIの明示 `project operation` も現在の同sessionのlive WSを使う。
- PJ変更の期限は接続準備から継続して計り、期限切れのchangeの送出を避ける。HTTPの個別timeoutにも残り時間を適用する。終端未確認なら最後に確認したjournalとoperation IDを維持する。HTTPの応答は既知のstatus/codeの組で分類し、送出後に効果が確かめられない応答は結果不明にする。
- `files.rs` はworkspace→`ScopeReply` を照合し、一覧・検索・読込を同じscopeに束縛する。読込は期待pathと本文versionを検証し、保存・statusの引数は既読込で発行されたcanonical文書IDと、保存時の有限UTF-8 stdinだけとする。クライアントが合成したPJ/pathの証明や保存時の再読込ticketは不要。 `WriteStatus` を検証し、保存の受理と終端、statusの観測を別に返す。
- `git.rs` は `ScopeRequest`、`GitCommitDiffRequest`、`GitWorktreeDiffRequest` と既存の `History/Changes/CommitDiff/WorktreeDiff` を使う。version・workspace・commit/modeを照合し、path指定は型付き要求に固定し、既存型が提供するpath整合も検証する。CLIが返却に無いpathをechoとして補わない。

### TUIの操作と各状態の寿命

`WorkspacePersistent` は `Signals` に最大1個置き、新Viewerの初期化で結果を作り直さない。HTTP future/画面/入力権限はcontroller側にだけ置く。型付き終了報告用の有界なID・対象のsnapshotは通常runの端末復元より外側へ渡し、raw draftや認証secretは報告へ含めない。

| 所有と寿命 | 主な型候補 | 照合・取消 |
| --- | --- | --- |
| 開いている間の対象 | `WorkspaceOwner` に認証owner識別値、ローカルrealm、物理epoch、管理接続ID、workspace/tab/pane/run、PJとproject generation | controllerは最新の接続metadataと実runで送出前を照合。読取を適用する直前も照合する |
| 開いている間の画面とIO | `WorkspaceOverlay` に安定画面、入力generation、要求generation、最大1件のIO、scope/検索等。HTTPの完了は要求か記録かを示す型付き結果とする | readはowner・scope/期待path・要求generation・入力generationで採用。前処理中はmutationを止められる。送出済みmutationは記録ID/generationで受ける |
| TUI実行中の文書 | `WorkspaceDraft` 最大1件。元のscope/lease、文書ID、対象、原文/編集本文、cursor、編集revision、試行済み | owner失効で書込み権限を外し、元対象付き表示へ退避。退役draftの破棄確認を経て別文書を編集できる |
| TUI実行中の保存結果 | `SaveRecord` 最大1件。記録世代、文書ID、元対象、認証owner・lease識別値、送出時revision/hash、phase、最後に検証したreceipt | 送出済みは元記録へ反映。新規保存可否と結果照会可否は独立。保存記録に本文やgrantを保持しない |
| TUI実行中のPJ操作結果 | `ConfigRecord` 最大1件。記録世代、operation ID、元対象と接続・認証ownerの識別値、希望値、最後のjournalと確認状態 | 元記録への結果反映と現画面への採用を分ける。再照会は現在の同一ローカル認証ownerによるlive WSに束縛する |

- `view/tab/local_workspace.rs` は `pause_for_overlay`／`paused_overlay_event` に接続する。分離した有界HTTP処理をpollしながら、先に観測したキー・metadata・失効を処理する。処理単位は、取消可能な読取、または記録に束縛した1件のmutation/照会。mutationの前処理を終えたらcontrollerが現在のownerを検査し、記録を確保してから変更HTTPに引き渡す。引渡し後は受付が観測できなければ元IDで不明を保持する。
- 保存は `Version::of`、編集revision、文書ID、元owner/leaseを記録して凍結し、一回だけ `SaveRequest` を送る。元記録は遅いreceiptも整合と遷移を検証して更新できる。現在のdirtyを解除するのは、全owner・文書ID・現在も有効なscope/lease・revision・現在全文hashが送出時と一致するsavedだけ。以後の保存は明示再読込した別文書IDから始める。ローカル記録を忘れても旧文書の試行済み印は残す。
- PJ変更は送出まで旧PJ generationを検証する。送出後は元のconfig記録へjournalを反映し、現画面へは同じ認証owner/realm/物理管理接続/workspace/tab/pane/runと最新stateの希望PJ一致で採用する。自分の変更によるproject generation進行でも元journalは受理できる。その `MetadataChanged` でも旧file scope・draft権限と旧readを退役させる。送出後に最初に観測した希望PJのgenerationを採用候補へ固定し、別のPJ遷移/owner失効では候補を退役する。さらに最新stateの後のcatalogを同epoch/同workspaceで読み、成功journal内のsource_revisionと現在catalogのsource_revisionが等しい場合だけ自動採用する。候補generationも現値と一致させる。後続publication/確認不能では元記録への結果反映だけとし、明示的な現PJ再確認で新scopeを得る。無関係な更新で自動採用しないことはあるが、変更を再送せず既知結果も消さない。[D9](decisions.md)

再照会は同じ文書ID/operation IDを対象にした個別の操作として、その記録の世代を再捕捉する。期限切れや読めない応答では、最後に確認したreceipt/journalを保ったまま確認状況を更新する。記録を忘れる操作は現HTTP待機終了後の確認で行い、サーバーの処理には作用しない。

## 入力・取消・復帰の流れ

1. `Ctrl+B` → `w` を新しい専用キーと `input.rs::Overlay` に割り当てる。通常ローカルのsettledなworkspace入口でpauseし、元の対象を捕捉する。通常端末へ流すキーとmodalキーは `Interactive` の別actionとし、開始可否、Esc、通常/extended key、prefixガード、paste振分け、mouse/wheel、Viewerの境界処理を一緒に結線する。特にP23のprefix中のmodal集合にも新画面を入れ、分割した `Ctrl+B` → `Tab` や番号キーで背後を移動させない。
2. 開く・画面遷移・確認・確定・記録・復帰・失効ごとに新しい入力generationを設定し、 `begin_overlay` / `suspend_input` と `quarantine_batch_tail` で同じreadの残り、未完のprefix/paste、古いマウスフレームを隔離する。転送や入力ACKの退役が必要なら既存経路を先に完了する。pasteは新modalだけ512KiBで取得し、編集後の総量も検証する。PTYのpasteや質問の既存上限へ引き継がない。
3. editorはUTF-8 byte境界とCRLF一組を移動単位とし、元の混在CRLF/LF・TAB・末尾bytesを維持する。renderはsafeなセル列と縦横viewportだけを作る。上下の希望列、TABの4列境界、全角幅を使い、制御文字やBidiを可視化する。貼付は本文として一括検証し、挿入失敗時は原文とcursorを保つ。
4. `Ctrl+R` は読取futureを取消し、要求generationを退役してloadingを解く。戻り先は同ownerで最後に描画した安定画面で、失効済みなら対象変更画面とする。Escでその画面へ戻り、自動再読込はしない。送出済みの保存・PJ変更の待機/記録にはread取消を適用しない。記録表示は待機中も開け、照会と忘却は待機完了後に行う。[D6](decisions.md)
5. owner失効、記録への遷移、または確認の取消で、入れ子の確認と未確定のquit意図を退役させる。キーボードの `Ctrl+B` → `q` はdirty時に初期「編集を続ける」の確認を通す。Signalは確認を待たず元の終了理由と既知IDを返す。
6. 閉じる時や画面内WS切断では、まずmodal、入力、read、旧レイアウトを退役し、dirty draftとID付きの結果を確保する。通常のtransport切断だけを元ローカル認証・同tabに対する既存の有界復帰処理へ明示的に渡す。新接続で元pane/runを照合し、同runまたは同tabの安全な再選択の描画・ACK後に入力を解放する。認証失効・元tab消滅・復帰不能時は `view.rs` の型付き報告を既存端末復元処理でも保持し、 `soda.rs::report_terminal_exit` がID・元対象・照会構文をstderrに出し元のexit分類を使う。報告には本文や秘密を含めず、旧記録の照会資格は新規ログインに継承しない。

## 設計判断

- D7に従い、共有するのは現在のwireの有限な値と検証だけとする。既存二種類のtransportとserverの認可を使うことで、汎用HTTP framework、新crateやregistry依存、server側ファイル/Git/認可の拡張を要しない。
- D5・D6に従い、画面と読取の取消、受理済みmutationの記録、現在の文書/PJへの適用を独立させる。同じPJ値に戻る場合もownerの世代を検査し、元IDでの観測は画面を閉じた後も可能にする。

## tasks への申し送り

| 単位 | 主な変更と検証 | 順序 |
| --- | --- | --- |
| T1 共有型・実管理ID・通常CLI workspace/PJ | apps/management-client、CLIの基礎入口とPJ操作。有効な通常認証、厳格な応答、切断前後やstale/Busyを点検 | 最初 |
| T2 通常CLIファイル/Git | CLI workspaceのdispatchと `files.rs/git.rs`。既存DTO・文書IDとphase、Git四読取りを点検 | T1後 |
| T3 通常TUIの一連の操作 | ローカルtransport、controller/editor/render、所有・入力・復帰・出口。manifest/lockfileはここで更新 | T1後。T2と同waveは実変更ファイルが分離できる場合のみ |
| T4 実経路と手順 | `docs/{sodactl,tui,workspace-files}.md`、通常両TUI入口とCLIを通す隔離fixture、`scripts/smoke` の専用入口。既存Vue/Git/送信/質問回帰、実負対照と同じ正例の再通過 | T2・T3後 |

T1〜T3は状態・通信・対象の所有を変えるため独立taskcheck対象。T4はcrossにまとめる。独立architecture点検ではD6のread取消・loading解除・安定画面への復帰に加え、送出済み記録がその取消から独立することを確認する。T3のtaskcheckと結合検証でも同じ経路を確認し、固定pairの正式スモークと新しい独立最終レビューへ渡す。
