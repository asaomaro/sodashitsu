# 構造設計 · 通常TUIの履歴閲覧・選択・コピー

## アーキテクチャ概要

承認済みの[仕様](design.md)を、投影と本文の計算、Viewerの入出力所有、通常入口の結合へ分ける。サーバーは既存の行投影を生成する。TUIではViewerだけが現在の投影、実際に描画した範囲、接続先、外側TTYの各契約を結び付ける。

```mermaid
flowchart LR
    Render["terminal::render<br/>現行の行投影"] --> Projection["projection::Snapshot"]
    Render --> Web["Webの現行行パーサ"]
    Viewer["Viewer<br/>接続と描画の現在性"] --> Projection
    Viewer --> Browse["scrollback<br/>セル・選択・検索"]
    Viewer --> Screen["screen::VisibleBody"]
    Screen --> Browse
    Screen --> Projection
    Viewer --> Graphics["graphics::plan"]
    Graphics --> Screen
    Viewer --> Input["Interactive / Decoder"]
    Input --> Browse
    Viewer --> Connection["TabConnection<br/>既存確認・ACK・PTY入力"]
    Viewer --> TTY["Terminal<br/>単一writer・外側TTY復元"]
    TTY -- "probe時の既存デコーダ" --> Input
```

## コンポーネントとファイル責任

同じファイルの編集は一つのタスクで扱う。各行のテストは記載の責務に含める。既存の同名モジュールは下記のパスで区別する。

| 責務 | 所有するファイル | 境界を越える契約 |
| --- | --- | --- |
| T1 · 行投影・セル・本文 | `crates/terminal/src/render.rs`、`crates/tui/src/{lib.rs,projection.rs,projection/tests.rs,scrollback.rs,screen.rs,graphics.rs}`、`web/src/protocol.ts`、`web/tests/{fixtures.ts,protocol.test.ts,terminal-history-trim-fixture.json,browser.spec.ts}` | `Snapshot` / `Row` の閲覧用getter、`scrollback` の純粋な状態操作と検索ステップ、`VisibleBody` と当たり判定。Webの行生成fixtureも更新する |
| T2 · 入力・Viewer・外側TTY | `crates/tui/src/{input.rs,input/scrollback.rs,input/tests.rs,interactive.rs,tty.rs,view.rs,view/tab.rs,view/tab/scrollback.rs,view/tab/machine.rs,view/tab/machine/ownership_tests.rs}` | 閲覧・通常入力・復帰の境界、表示証拠、型付きマウス送信、端末のquery/restoreとOSC書込み。既存 `TabConnection` と `Target` のAPIを利用する |
| T3 · 通常入口の結合・利用文書 | `scripts/smoke_terminal_scrollback.py`、`scripts/smoke`、`.aidev/config.yml`、`docs/tui.md` | 通常入口と固定バイナリのfixture、隣接する既存ローカル/SSH検証、実端末の観測。既存fixtureから利用できるところはimportする |

Rust/Webの別の既存fixtureで現行の行オブジェクトを直接組み立てている場合もT1が更新する。T2管理ファイル内の行fixtureは現行の `RenderRow` をserializeする既存の経路を利用する。親計画と進捗台帳の更新は主担当が行う。行メタデータの拡張は `RenderRow` と両クライアントの現在パーサに閉じ、`ws.rs`、ターミナルkernel、保存形式は現行の入口を使う。 [RenderRow](../../../crates/terminal/src/render.rs) [Rust行パーサ](../../../crates/tui/src/projection.rs) [Web行パーサ](../../../web/src/protocol.ts) [仕様](design.md)

## インターフェースとデータモデル

Rust内の境界名と下記の入出力をT1/T2で共有する。型のフィールド可視性は必要な呼出元までにする。

### T1が提供する行・選択・検索

| 型・関数 | 構造と責務 |
| --- | --- |
| `Snapshot::buffer_kind() -> BufferKind` | `Normal` / `Alternate`。既存 `buffer()` のアクティブバッファと同じ判定を用いる。 `Row::wrapped()` は次行への継続、 `Row::wide_wrap_pad()` はその行末の専用空き。現行の両パーサは必須値を検査し、既存の `Row::columns()` を本文の座標基準に使う |
| `scrollback::CellPos`、`Selection` | セルは完全なRowKeyと0始まり列。選択は文字/行/検索一致の種別、アンカー・終端、順序付けられた範囲全行のkey列、投影の桁数を持つ。上限超過状態は同一sequenceと端点だけを持ち、抽出の証拠にできない |
| `scrollback::Browse` | 上端key、0始まり水平位置、セルカーソル、選択、検索ドラフトと確定語/検索方向、利用者向け状態。ViewerのOwnerへ束縛され、現在Snapshotを引数で借りる |
| `Browse::open(snapshot, viewport)` / `reconcile(snapshot, width, height)` | 描画済み通常viewportの投影座標と本文の幅/高さを値で受け取り、初期化する。更新/リサイズで範囲を再解決し、上端候補を新しい本文高でクランプ。同じ連続行列であることを選択の証拠として検査する |
| `Browse::apply(snapshot, width, height, command) -> BrowseEffect` | `BrowseEffect` の `Unchanged` / `Redraw` / `Search(SearchJob)` / `Copy(CopyCandidate)` / `Exit` を返す。コピーを確定した命令は下記の `copy_text` を使い、抽出失敗は閲覧内の通知へ反映する。媒体への送信はViewerが行う |
| `Browse::view(snapshot) -> BrowseDraw<'_>` | 現在投影について解決済みの絶対行上端、水平位置、閲覧カーソル、種別付きの強調範囲を貸し出す。未解決の古い端点を描画へ渡さない |
| `Browse::copy_text(snapshot) -> Result<CopyCandidate, CopyError>` | 現在の選択を再検査して、`CopyCandidate { text: String, proof: SelectionProof }` を返す。`SelectionProof` は選択種別、セル端点、順序付けられた全行key列、桁数を値で保持する。無選択/空・範囲無効・上限超過を区別する |
| `Browse::validates_copy(snapshot, &SelectionProof) -> bool` | 現在の選択と証拠が同じ範囲を表し、すべての行・列が現在投影で依然有効かを確かめる。Viewerの受付直前に使い、UTF-8は再抽出しない |
| `SearchJob::step(snapshot) -> SearchStep` / `Browse::accept_match(snapshot, match_range)` | jobは開始sequence、方向、開始セル、論理行走査の現在位置、比較状態と上限カウンタを保持する。`More`、`Found(CellRange)`、`NoMatch`、`Limit`、`Stale` を返す。`CellRange { from: CellPos, to: CellPos }` はViewerの所有確認を経て同じBrowseへ適用する |

T2は既存Decoderから `BrowseCommand` を組み立てる。共有する命令は `Move { unit, direction }`、`ScrollTo { top }`、`StartSelection(SelectionKind)`、`SelectRange { from, to, unit }`、`Search(SearchCommand)`、`Confirm`、`Cancel`、`Exit`。`SelectRange` はヒット済みの絶対行/列の組と文字/単語の単位を取る。`SearchCommand` は `Start(Direction)`、`Insert(String)`、`Backspace`、`Clear`、`Repeat { reverse: bool }`。確定と取消は `Confirm` / `Cancel` を使う。検索編集中かをViewerからInteractiveへ反映し、Esc/Enterや印字キーの解釈を選ぶ。

検索の共有文字処理はコピーと同じwrap pad、改行、結合文字と空白の扱いを使う。走査用のモデルは現在行とセル/byte位置を借り、各スカラーを元のセルに対応させる。有界な検索語と位置リングだけを保持し、前/後方の処理は最大1周する。入力や切替に応答できるよう、各stepは設計のセル/byte上限の早い方で返す。走査が終わるまでSnapshotや行オブジェクトを保持しない。 [対応する固定TSと現行のセル情報](design.md#固定typescriptとの対応)

### T1が提供する描画の範囲

`screen::visible_body(snapshot, pane_area, viewport) -> VisibleBody<'_>` の `viewport` は `Live { rail }` または `Browse(BrowseDraw)`。見出し行を除く計算はこの入口で行う。 `VisibleBody` は借りたSnapshotと連続する行key列、投影の左端列、画面上の本文領域、利用するカーソルと強調、レールを持つ。

- `VisibleBody::geometry() -> BodyGeometry` は借用を含まない。本文とレールの矩形、投影の最初の行/列、実表示行/列数、レールのつまみ位置と長さを保持する。 `BodyGeometry::hit(x, y)` は本文なら投影の絶対行/列、レールならレールの相対行、それ以外は `None` を返す。
- `screen::pane_body` と `pane_cursor` はこのbodyを参照する。 `graphics::plan` も同じbodyの行/列を使う。消去は割当の本文領域で行い、レールと画像は計算済みの別領域へ描く。非アクティブペインと機能を使わない既存入口は閲覧状態やレールを渡さない。既存公開の `screen::paint` の単独ペイン呼出しは通常表示のまま。
- Viewerはframeごとに同じbodyを文字/画像/カーソルへ渡し、次のreadへ残すのは `BodyGeometry` の値だけ。 `Browse` が受け取るのはgeometryから取り出した投影座標と寸法で、 `scrollback` は `screen` に依存しない。ヒットの絶対行/列からRowKeyやアプリ座標を求めるのは、証拠と一致した現在Snapshotに限る。

[既存の本文と画像のアンカー](research.md) [表示範囲の仕様](design.md#表示範囲と追跡)

### T2が所有する現在性と入力

| 型 | 所有と使い方 |
| --- | --- |
| `Owner { realm, connection_epoch, scope, target, buffer }` | `view/tab/scrollback.rs` が構成する。共有型は `interactive.rs` に置く。realmは現行 `MachineRealm`（ローカルは `None`）、scopeは現在 `TabSelection::scope`、targetは完全なpane/run、bufferは `BufferKind`。Viewerの生成と実WS/購読の交換ごとに新しいローカルのUUIDを `connection_epoch` に使う |
| `DrawEpoch` と `FrameWitness` | 世代は `input.rs` で共有する非再使用の値。単一TTYに属するInteractiveがマウス利用可否にかかわらず発行し、Signalsとともに移るときも番号を使い回さない。 `FrameWitness` はOwner、既存 `Stamp`、draw epoch、画面サイズ、 `BodyGeometry`、現在 `InputModes` を持つ。Viewerが現在のframeの書込みとACKを確認した後に公開する |
| `BrowsePhase` | Viewerが `Off` / `Open(BrowseSession)` / `Returning(ReturnFence)` を所有する。 `BrowseSession` はOwner、純粋なBrowse、ローカルgesture、実行中の検索/未受付コピーを持つ。 `ReturnFence` はOwnerと退出以降の描画を要求する境界。Interactiveの既存 `Overlay` と入力許可はViewerが指示する状態で、別の閲覧カーソルや選択を持たない |
| `OuterMouse { epoch, position, kind, button, modifiers }` | `input/scrollback.rs` の有界なSGR解析を使う。Decoderが先頭byteの適格性とepochを照合し、受理した報告だけを `Action::Mouse(OuterMouse)` から `LocalAction::Mouse(OuterMouse)` としてViewerへ渡す。マウス機能を有効にした通常workspace-tabだけで使用する |
| `Interactive::read_batch(bytes) -> InputBatch` | 通常workspace-tabのViewer向け。1回の物理readのキー、貼付け、型付きマウス、ローカル命令を受信順で渡す。イベント数と一時データは既存のreadとdecoderの予算内。既存の単独表示・モーダルの入力経路には現在の `read` を使う |
| `PaneMouse` / `Job::Mouse` | Viewerが `FrameWitness` とOuterMouseを照合し、通常入力用なら1始まりのアプリ座標と識別情報を構成する。 `Interactive` の同じ有限キューと単一in-flight枠で `Job::Mouse` を扱う。代替スクロールの矢印もこのジョブに由来し、現在性の照合前の汎用キー変換を避ける。 `Job::Mouse` には検証済み候補のアプリ座標、Owner、Stamp、epoch、モードと有効期限を入れる |

`Interactive::invalidate_mouse_frame()` は新規描画・サイズ更新・切替の開始でepochを非公開にし、取りかけのCSIの先頭情報を保つ。その間に始まったSGRは無効として消費する。`Interactive::publish_mouse_frame(epoch, pending_bytes)` は外側TTYのマウス能力が使え、現在の描画が確定した時にだけ呼ぶ。`Decoder` に渡すcontextは通常入力可否に加えて公開epochとマウス待機境界を持ち、通常キーの既存境界をそのまま使う。最初の `ESC` がまだSGRか判明しない段階で `start_mouse_epoch: Option<DrawEpoch>` を保持する。先頭byteが適格でマウス用epochが公開中の場合だけ `Some(epoch)`。完成時のDecoderで `Some(epoch)` が現在公開中のepochと一致する場合だけ `OuterMouse` を作る。先頭が不適格、未公開、または世代不一致のSGRは構文だけ消費する。この時点を通った報告は、閲覧開始などの境界を起こす候補として `InputBatch` に保ち、Viewerの事前走査へ渡す。

Viewerはbatchを配送する前に受信順で走査し、現在の所有状態で適格なローカル命令または描画済み範囲に対するマウスヒットのうち、最初に境界を起こすイベントを1件選ぶ。選んだイベントだけを実行し、その前後を含む同じreadの他イベントは配送しない。決定後に末尾の未完トークンを不適格にし、構文を追う。境界がなければ受信順に処理し、キーの後やマウス押下の後に続く解放なども同じ有限キューへ順に入れる。読み出し途中の通常マウスに既存 `Interactive::route` の最初のローカル操作でreturnする挙動を適用しない。

マウスの配送直前は `FrameWitness`、Owner、sequence、epoch、InputModes、期限、通常操作の許可を全て比較する。アプリ用encodingへの変換はこの確認後に行い、既存の `TabConnection::input` と `PendingInput` を使う。gestureは直前の押下に対応するOwner・画面位置の幾何・モードを保持し、各move/upの報告には取得時の個別epochを要求する。古いジョブは座標の再計算なしで破棄する。 [既存のInteractive、TabConnection、モードと固定TSの対応](design.md)

### T2が所有するコピーと外側TTY

| 型・操作 | 所有と確定点 |
| --- | --- |
| `CopyIntent` | Viewerにある未受付の1件。閲覧Owner、確認時のStamp・DrawEpochとT1から受け取った `CopyCandidate` を保持する。50ms以内のwriter獲得を待つ間、キューに届いた失効や投影更新を先に処理できる |
| `Terminal::frame_writer()` / `Terminal::send_osc52(guard, text)` | 単一TTY writerを共有する。Viewerがwriter獲得後に受信キューと現在性を再検査し、未受付からTTYの書込みへ移す時点で受付確定。Terminalは確定した送信を250ms以内に一度だけ行う |
| `Osc52Outcome` とbyte進捗 | `Sent`、`NotSent`（0 bytes）、`Unknown`（部分）を区別する。既存 `write_all` の下で成功した各writeの返却バイト数をTerminal側のカウンタへ加算する。期限でfutureを落とした場合も累積バイト数を総送信長と照合して結果を確定する。書込み前にOSCの汚染可能性をTerminalのledgerへ記録し、部分書込みはwriterを持ったまま既存の復元期限内でCANを送る。復旧失敗時はdirtyを保持してTTYエラー経路へ渡す。完送または復旧完了までdirtyを解消しない |
| `MouseLease` | `tty.rs` が管理する。検査済みtracking/encodingごとに `Borrowed` または `Changed { previous, requested }` を持つ。 `previous` は各modeの初期DECRQM結果を含み、未応答、0、可変set/reset、恒久set/resetを区別する。破棄してよい能力判定と、戻すべき状態は別のフィールド |
| `Terminal::enter` / `restore` / `Drop` | `view.rs::run_target` が対話型workspace-tabにだけ外側マウス取得を要求する。両集合を分類後、変更がある集合を初回write前に復元対象へ記録する。完全一致の既存設定は借り、恒久競合・不明・不整合では書換えを始めない。検証probeで期待の集合を確認した時点で1003/1006または1002/1006の入力能力を公開する |

受け取った定義済みモードだけを変更する。変更後のprobeが期待と異なる場合、変更した集合の候補をresetして元の可変setを戻す。借用集合と恒久・非対応値は書き換えない。初期設定中のSignalや部分writeでも、write前に立てた台帳を既存restoreとDropが見る。画像とOSCの中途列を閉じる必要があればCAN/STを先に送り、マウス・画面等の復元とtermiosを試みる。probe後のロールバックを確認できなければ通常起動を中断し、既存復元の経路に移る。この機能の端末取得は外側TTYの生存期間に属し、WSや機器の交換に付き合って再取得しない。 [外側TTYとコピーの仕様](design.md#外側端末のマウス所有とコピー)

## 処理フロー

### 受信、閲覧、復帰

```mermaid
sequenceDiagram
    participant D as Decoder / Interactive
    participant V as Viewer
    participant B as Browse / VisibleBody
    participant T as Terminal
    participant S as TabConnection
    D->>V: 閲覧入口
    V->>D: 通常入力停止・残りのreadを隔離
    V->>B: 描画済みの現在投影でopen
    S-->>V: 現在runの投影更新
    V->>D: 旧DrawEpochを無効化
    V->>B: reconcileと共有viewport
    V->>T: 文字・画像・カーソルを書込、画像台帳を確定
    V->>S: 新しいstampをACK
    V->>V: 閲覧のFrameWitnessを確定
    opt 外側マウス能力あり
        V->>D: 閲覧のマウス用DrawEpochを公開
    end
    D->>V: 明示退出
    V->>D: 入力停止を維持、旧epochを破棄
    V->>B: 現在投影の最新表示
    V->>T: 最新範囲を完全描画、画像台帳を確定
    V->>S: 新sequenceならACK
    V->>V: 最新Ownerと描画/ACKを照合
    V->>D: 待機byteを隔離、現在InputModesで通常入力を再開
    opt 外側マウス能力あり
        V->>D: 通常表示のマウス用DrawEpochを公開
    end
```

- `suspend_for_switch`、`display_tab`、機器の切断/引継ぎ、アクティブペイン/バッファ変更、排他的overlayへの移行は、Viewer側の閲覧と未受付の操作を破棄する共通入口を通す。Signalsを移す前にマウスの公開epochを取り下げる。受理済みのPTYリクエストは既存の応答所有へ残す。
- `draw_graphics_frame` は `Terminal::finish_frame` と一致する実描画の候補をViewerに返す。 `present` は既存ACKが通った候補だけを公開する。ローカル再描画は同じsequenceの既存ACKを照合する。復帰待ちは `ReturnFence` より新しい通常描画、現在のACK、既存の切替/投影/受信キュー条件の全てを `resume_input` に要求する。ACK中のサイズ変更は復帰を遅らせて通常範囲を描き直す。
- 閲覧中の検索はViewerのループの進捗イベントにする。1 step後はstop・既存入力・socket・描画の処理へ返る。次stepまたは一致適用時にOwner/sequenceを照合し、退出・失効・再検索・新しい投影で旧jobを破棄する。選択のエラーは現在の閲覧状態内の通知へ返し、既存の投影/TTYエラー経路を使って媒体の失敗を報告する。

### コピー確認から書込み

```mermaid
sequenceDiagram
    participant V as Viewer
    participant B as Browse
    participant T as Terminal
    V->>B: 現在の選択と抽出を検査
    B-->>V: CopyCandidate（有界なUTF-8とSelectionProof）
    V->>T: writerを獲得
    V->>V: キュー・Owner・FrameWitnessを再照合
    V->>B: validates_copyで選択証拠を再照合
    alt 未受付の状態が失効
        V->>V: 候補を破棄
    else 受付確定
        V->>T: OSC 52の単一書込み
        T-->>V: Sent / NotSent / Unknown
        V->>V: 最新範囲の復帰待ちへ
    end
```

受付後のwriteを外側のQuit/Signalとのselectで打ち切らない。期限と復元をTerminalが所有する。Viewerの状態/受信処理はその有界なwrite後に再開し、通知を元の表示対象に限って反映する。端末への送信結果の型にはクリップボードの保存成否を含めない。 [既存のwriterと端末単独対照](research.md)

## 設計判断

- 入力の所有をViewerとInteractiveの現在の境界に載せる。タブや機器の引継ぎで移るSignalsへ閲覧状態を置く案は、旧宛先と新宛先の状態が同じ寿命になり、行とコピー候補の解除点を増やす。Viewer側の所有と、Interactiveの再利用されない描画世代を組み合わせる。
- 表示範囲は借用中の `VisibleBody` と確定時の小さい `BodyGeometry` を使う。別個の履歴rendererやクリック用のviewport再計算を持つ案は画像/文字の座標をずらす。固定TSのCopyTarget、bufferText、mouseとscrollbarの責務に対応させ、現行行・現在性へ接続する。
- `SearchJob` はViewerが進める有界な純粋計算にする。バックグラウンドへSnapshotを移すと過去の大きな履歴を保持する。コピーの未受付と受付済みをViewerとTerminalで切ることで、別スレッドやhelperを増やさず期限・部分writeと復元を一つのwriterへ集約できる。

## tasks への申し送り

1. T1/T2の型と入出力を先に確定する。T1/T2は編集ファイルが分かれるためソース作成を並行可能とする。T2が参照するT1の型はこの契約で固定し、先行タスクのコンパイルや完了をソース作成の前提にしない。既存共有ファイルの追加変更が発生した場合は編集者を一意に割り当ててから差分を合わせる。T3のfixtureと文書も承認済み操作仕様から先に作れる。
2. T1は現行プロトコル/行追跡、T2は描画/ACKと入出力所有のため、タスクごとの独立点検を行う。T3の結合fixture・文書はcrossで点検する。採用する既存anchorと検証コマンドはtasksで記録する。同readの通常キーとマウス押下/解放が順に配送される正例、マウス自身で閲覧を開始できる例、適格な境界が複数あるreadで最初の1件だけが実行される例を検証する。入口・退出・検索取消の前後の他イベントや末尾に始まった未完トークンは不達を観測する。製品の実観測は実外側端末の表示・クリップボードと実PTYを用い、Webの厳密パーサの結合はブラウザが受けた投影と描画で確認する。
3. 全ソースとfixtureを凍結した後、主担当が `pnpm --dir web build` で配布assetを生成し、source/distのハッシュを記録して固定する。生成済みassetを `include_bytes!` するCargo buildをその後に行う。Cargoは既存release targetで `--release --locked` を使い、固定した正例binを残す。タスクごとの検証/点検とローカルコミット、同じ正例と意図した負対照の結合、cross、別worktreeの起動、fresh finalを行う。製品条件を変える負対照は別candidateにし、正例の同一性を再確認する。 [埋込み](../../../crates/server/src/runtime/assets.rs) [受け入れ基準](design.md#受け入れ基準との対応)
