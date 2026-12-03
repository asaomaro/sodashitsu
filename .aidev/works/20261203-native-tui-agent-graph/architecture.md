# 構造設計：通常TUIの連携グラフ

## アーキテクチャ概要

通常TUIの一つの外側TTYにグラフとライブ窓を載せる。グラフ画面はローカル管理WSを使い、ライブ窓だけが対象ペインの接続を持つ。サーバーのHubはグラフの現在観測と保存、既存の起動処理を所有し、WSの受付・応答の寿命から、受付済みペイン追加ジョブの寿命を分ける。 [設計](design.md) [調査](research.md) [固定版の一次照合](primary-notes.md)

```mermaid
flowchart LR
    V[通常TUIのViewer と外側TTY] --> G[グラフ画面とフォーム]
    V --> W[対象を固定したライブ窓]
    G --> M[親の管理WSと機器全体の構成]
    W --> C[単一ペインの投影WS]
    M --> A[通常管理WSのグラフ受付]
    C --> P[既存のPTY投影・入力]
    A --> H[Hubの現在観測とグラフ設定]
    A --> B[既存Brokerの操作記録と起動枠]
    B --> O[OperatorLaunchのグラフ追加ジョブ]
    O --> H
    H --> P
    H --> D[現行構成・graph_links Document]
```

## コンポーネント / モジュール

| 配置と実装起点 | 責務と依存 |
| --- | --- |
| `crates/protocol/src/graph.rs`（追加、既存 `lib.rs` から公開） | グラフ画面の観測、ペイン追加の要求と結果の閉じた型・上限。サーバー、TUI、必要な範囲のCLIで共有できるID・ペイン観測の純粋な検査を置く。保存や処理の状態機械、UI用の座標は持たない。CLI側の出力とVueの厳格な現行電文を維持する。 [CLIの型境界](../../../crates/sodactl/src/graph_reads/wire.rs#L34) |
| `crates/domain/src/graph_links.rs` と `crates/server/src/runtime/panes/{graph.rs,hub.rs,mod.rs}` | `Document` は利用枠の正本。公開に必要な線の識別子・種類・停止・使用数・上限だけを読むアクセサを置く。 `State::graph_observation` に隣接する観測で現行構成、run、保存済み設定とforkを合わせ、`graph_screen_read` の型にする。永続予約・払戻しの順序と既存公開線の形は維持する。 [使用枠](../../../crates/domain/src/graph_links.rs#L560) [現行観測](../../../crates/server/src/runtime/panes/hub.rs#L741) |
| `crates/server/src/runtime/{ws.rs,ws/graph.rs}` | メソッドの振り分け、入力サイズ、物理WSの通常grant、要求ID、返信の送信境界を担当する。有界な候補取得・結果照会を既存Hub／Brokerへ渡す。監督設定やプロセスをWSハンドラー内で進めない。 `ws/graph/runs.rs::Screen` の設定watchを利用する。 [既存の受付](../../../crates/server/src/runtime/ws/graph.rs#L109) [設定購読](../../../crates/server/src/runtime/ws/graph/runs.rs#L151) |
| `crates/server/src/runtime/operator_requests/{graph.rs,records.rs}`（`graph.rs` 追加）と既存 `operator_requests.rs::Broker/OperatorLaunch` | `OperatorLaunch::Graph` が確定済み内容、対象、試行期限、同じ通常ログインの `CallerGrant`、既存起動枠を保持する。Brokerの操作記録に発行済みID、受付、経過、結果を置く。WSが閉じても操作の所有者はジョブであり、再照会は同じ有効なセッションの通常管理WSからできる。既存のoperatorと同じ容量管理を使う。 [既存の起動所有](../../../crates/server/src/runtime/operator_requests.rs#L37) [操作記録](../../../crates/server/src/runtime/operator_requests/records.rs) [セッション資格](../../../crates/server/src/runtime/caller.rs#L8) |
| `crates/server/src/runtime/panes/operator_jobs.rs` と `panes/hub.rs` | 選んだ既存タブのSplit、同一ペインへの予約・spawn・設置、未設置の子の回収を行う。構成の照合と保存をHubで直列化する。監督線は現行のパッチ検証・保存・読直しを再利用し、`CallerGrant` とジョブの期限を確認してから既存保存に渡す。受付時点を過ぎた保存や子の結果は、資格失効や返信用WSの終了を理由に放棄しない。 [既存の予約・設置](../../../crates/server/src/runtime/panes/operator_jobs.rs#L114) [既存の線保存](../../../crates/server/src/runtime/panes/hub.rs#L750) |
| `crates/tui/src/view/tab.rs::Viewer`、`view/tab/graph.rs`（追加）と `connection/tab.rs::TabConnection` | Viewerが外側TTYと入力状態を持つ。グラフ画面が描画・座標・タグ・フォーム・鮮度・現在の一窓を担当する。 `TabConnection` は親WSの唯一の読取り元とし、グラフ中は機器全体の構成とグラフ電文を先に処理する。元の通常画面は復帰用に記録し、そのタブの消失をグラフWSの失効と分ける。 [既存の構成受信](../../../crates/tui/src/connection/tab.rs#L1536) [既存の投影停止](../../../crates/tui/src/view/tab.rs#L2587) |
| `crates/tui/src/view/tab/graph/window.rs`（追加）、既存 `connection.rs::Endpoint::connect_in_tab`、`projection.rs`、`screen.rs`、`interactive.rs`、`input/{extended.rs,../input.rs}` | 窓の物理WS一つ、現在の投影と表示領域、入力所有を保持する。ViewerのTTYを借り、既存のVT描画・画像・マウス・貼り付け・clipboardの部品を適用する。通常のビュー全体をネストしない。窓も他クライアントの実PTYリサイズや入力を排他制御しない。修飾キーの区別は窓の入力ルートだけに適用する。 [対象固定の接続](../../../crates/tui/src/connection.rs#L350) [ビューポート](../../../crates/tui/src/screen.rs#L205) [描画済み入力の所有](../../../crates/tui/src/interactive.rs#L19) |

## インターフェース / データモデル

- 画面観測は `GraphScreen` 相当の型で、構成上のpane/run、設定改訂と停止、最大512の設定線と512のforkを返す。全64ペインと256KiBの上限、閉じた形・ID・関係の重複をサーバー送信とクライアント受信で検査する。名前は `SessionDocument` をworkspace＋tab＋paneで照合して得る。設定本文はフォームを開いたときだけ既存の `graph_links_get` で読み、使用数は `graph_screen_read` で正本を観測する。 [設計の電文と鮮度](design.md#インターフェース--取得と鮮度)
- `GraphPaneOptions` / `GraphPaneAdd` / `GraphPaneReceipt` / `GraphPaneContinue` 相当の電文は既存管理WSに置く。要求・結果は8KiB以内。必須項目を省略できず、IDは小文字ハイフン付き非nil UUID、`target_stamp` はSHA-256の小文字16進64桁、`attempt` は1〜65535の整数。`kind`、監督役、名前、対象は受付後に変更できない。通信型に保存文書・認証秘密・内部予約IDを載せない。 [設計の受付電文](design.md#共有設定と既存タブへのペイン追加)
- Hubが `target_stamp` を既存レイアウトdigest、所属、挿入基点のペインID・現在のrun ID（未稼働ならnull）、採用cwd・shellから組み立て、受付と適用で再確認する。Brokerが通常セッション・起動世代・対象に結び付けて `operation_id` を発行する。未受付記録は全64件、セッション1件、5分。受付済みIDの再到着は同じ内容なら読取り、内容が異なるか未発行・期限切れなら拒否する。完了記録は256件・10分。進行中は全体2件・セッション1件で既存の起動容量を共有し、精算中の枠は再利用しない。同じ有効なセッションかつ現在の値と一致した `expected_attempt` だけが、確実な未適用段階の継続を始める。
- TUIのグラフ所有値は機器・親の接続世代・開画面の世代で構成し、要求IDと設定watchの購読IDを照合する。元の通常画面はworkspace・tab・pane・runを控える。ライブ窓の所有値には別の物理接続、同じ対象のrun、描画世代、領域と表示先頭を含める。フォームは編集中の下書きと、送信済みの不変な `operation_id`／試行の追跡を区別する。受付済みのジョブをフォームからキャンセルする導線は置かない。

## 処理フロー / シーケンス

### グラフ、窓、通常画面

```mermaid
sequenceDiagram
    participant U as 外側TTY
    participant V as Viewer
    participant M as 親の通常管理WS
    participant W as ライブ窓の投影WS
    U->>V: Ctrl+B, a
    V->>V: 旧入力を止め、元の通常画面を記録
    V->>M: pane_unsubscribe_all、設定watch、graph_screen_read
    M-->>V: 機器全体の構成と現在観測
    V-->>U: グラフを描画
    U->>V: 選んだペインを開く
    V->>W: 所属と同じrunを照合して購読
    W-->>V: 一つの投影
    V->>W: pane_confirm
    W-->>V: 同じrunと最新投影の確認
    V-->>U: 窓のフレームを描画
    V->>W: 描画済みのpane_ack
    U->>V: 現在の窓の入力
    V->>W: 所有と描画位置を照合して入力
    U->>V: 窓を閉じる、または通常画面へ移動
    V->>W: 入力失効・購読解除・接続破棄
    V-->>U: グラフ、または確認した通常画面を描画
```

グラフを開く際は入力を閉じた後、親WSをグラフの受信に切り替えてから停止応答を待つ。`state_changed` を元タブの `selection.verify` の前に処理し、元タブが消えたことだけでは親接続を切らない。画面に入った間だけ一件ずつ取得し、3秒周期・既存watch・明示更新を一つの取得へまとめる。古い表示は設計の6秒・読直し要求の境界で操作を止める。閉じる際にはwatchを解除し、元または窓で指定した現在のスコープ・runを確認して通常投影へ切り替える。復帰できない場合はグラフに理由を表示し、グラフも維持できなければ外側TTYを復元する。 [現行のスコープ確認](../../../crates/tui/src/connection/tab.rs#L1556) [鮮度](design.md#インターフェース--取得と鮮度)

窓の `pane_confirm` 応答の後、実描画と `pane_ack` を経て新しい入力所有を許可する。窓は既存ライブビューポートで表示先頭と可視カーソルを求め、画像とマウス座標もその同じ領域に合わせる。通常画面へ戻るときも通常タブ自身の描画・ACKを待つ。窓からの `Ctrl+Enter`・`Alt+Esc` は修飾を畳む前の入力で識別し、区別できない端末のため `Ctrl+B` からの代替操作を用意する。切断や遅延で旧窓の所有を失っても、通常のペイン停止を呼ばない。 [窓の詳細](design.md#ライブ端末窓と通常画面への復帰)

### ペイン追加と段階結果

```mermaid
sequenceDiagram
    participant T as TUIフォーム
    participant A as 通常管理WS
    participant B as Brokerの記録
    participant J as 受付済みGraph追加ジョブ
    participant H as Hubと既存の起動処理
    T->>A: options
    A->>B: 対象を確認してIDを発行
    T->>A: addで追加内容を確定
    A->>B: 通常grantとIDを確認して受付
    B->>J: 不変の追加内容とセッション資格を引渡し
    J->>H: 対象と期限を照合し、既存タブに作成
    H-->>J: 作成位置を確定
    J->>H: 確定したペインを起動し、同じrunを設置
    H-->>J: 起動の結果を確定
    opt 指定された監督役がある場合
        J->>H: 同じrunと現行改訂で監督線を保存
        H-->>J: 保存の結果を確定
    end
    J->>B: 最終phaseと確認できたlocationを記録
    T->>A: receipt または明示continue
    A->>B: 同じ有効なセッションと現在の試行を確認
```

| 期限切れまたは資格失効の発生点 | 確定するphase、保持する位置と次の操作 |
| --- | --- |
| 作成の保存が受理される前 | `rejected` ／ `deadline` または `unauthorized`。位置はnull。このIDから作成を継続しない。 |
| 作成確認後、起動受理前 | `start_failed` ／同じ理由。確認済みのworkspace・tab・paneとrun=nullを保持。同じ有効なセッションで同じ未起動ペインを確認できたときだけ起動を継続できる。 |
| 起動確認後、指定した監督線の保存受理前 | `supervision_failed` ／同じ理由で、起動済みの位置とrunを保持。同じ有効なセッション・run・所属・監督役を再確認し、監督設定のみ継続できる。監督指定のない確認済み起動は `ready`。 |
| 効果の受理後、結果待ちまたは子の回収中 | 該当の進行phaseと最後に確認した位置を維持し、枠は確定・回収まで保持。結果が確実に未適用なら上の失敗、確定済みならその結果に進む。新しい段階の受付前には同じ判定をやり直す。証明不能は `unknown` ／ `outcome_unknown` で、最後の確定位置のみ保持し、継続・再適用を拒否する。 |

有効なセッションでの `continue` のみ試行を進めて新しい20秒の期限を設定し、確実な未適用の段階だけを開始する。資格そのものを失ったセッションは継続できない。監督線と起動はクライアントからの後続送信に依存せず、フォームや物理WSが閉じても受付済みのジョブが精算する。shell起動には既存の通常spawn、engine起動には既存の `InitialLaunch` と予約・設置を用い、個別の起動・設定保存の期限も維持する。段階ごとの保存と設置は現行のHubの順序を使う。既に開始したI/Oに結果が出た場合はその結果を記録してから次段階を判断し、設置できない子は既存の回収完了を待って枠を解放する。 [設計R2の状態契約](design.md#共有設定と既存タブへのペイン追加) [判断 D6](decisions.md#d6-期限資格失効後は確定した効果に応じて継続を判断する)

## 設計判断

- 設定watchで既存の改訂を使いながら、使用枠は有界な別観測で得る。改訂・履歴から使用回数を導出したり、ポーリングで規則本文を読み直したりする方式を採らない。既存CLIとVueの閉じた形式を維持できる。 [判断 D2](decisions.md#d2-グラフ画面の有界な現在観測を追加する)
- 既存のビュー部品を窓の所有と可視領域に適用する。別TTYを開く方式、実PTY寸法を書き換える方式、全クライアントの入力を排他制御する方式は、既存の端末状態や別クライアントの正常入力に影響するため採らない。 [判断 D3](decisions.md#d3-窓をクライアント内で所有し実ptyの大きさを維持する)
- ペイン作成・起動・監督設定の一連の受付を既存BrokerとHubの所有に置く。旧互換層、新しいbroker、汎用グラフ描画やデコード基盤の切出しは行わない。新しいソースの置き場所はprotocolの型、既存Brokerのgraphジョブ、TUIのグラフ画面と窓を中心にし、既存のworker・UI・CLIを横断する整理はこのworkから外す。 [判断 D4〜D6](decisions.md#d4-ペインの作成起動と監督線の結果を区別する)

## tasks への申し送り

1. **T1 取得・使用枠・グラフ画面** — protocolの型、Hubの `graph_screen_read`、既存設定watch、`TabConnection` の親WSと構成扱い、ローカルの描画・選択・タグ・パン・ドラッグを同じタスクで結線する。上限・改訂を伴わない回数の更新・元タブ消失を確認する。独立 `taskcheck`。
2. **T2 ライブ窓と復帰** — 一つの対象WS、表示領域、既存VT描画・入力・マウス・clipboardと親画面への復帰をつなぐ。終了・所属変化・資格・表示前入力・修飾キーの縮退を確認する。独立 `taskcheck`。
3. **T3 共有設定フォームとペイン追加** — 現行パッチ、Brokerの受付とHubの既存タブ指定、段階結果、期限・資格失効・保存と子の回収を同じタスクでつなぐ。保存の競合と再送なし、確実未適用だけの継続、資格失効前後の各地点を状態表と照合する。独立 `taskcheck`。
4. **T4 実TTY等の結合と利用手順** — 実PTYの描画、実際の入力先、同じPID、隔離のengine、配布Vueの観測とCLI回帰、旧通常の実負対照、同一固定候補での再実行、正式な外部worktreeスモークを扱う。試験と手順の差分は `cross` で点検する。

T1〜T3はViewer・入力・サーバー受付を順次共有するため直列で進める。一つの操作を別workに分けず、各タスクは既存release targetで関係範囲を確認してからコミット・pushし、結合候補は重複ビルド・全量テストを避ける。実行とソース固定、工程記録は主担当が行う。独立最終レビューではT1〜T4を通した差分と設計R2の状態契約を確認し、修正差分は再点検する。 [PJの検証条件](../../../AGENTS.md) [実TTYの観測方針](design.md#異常系と検証方針)
