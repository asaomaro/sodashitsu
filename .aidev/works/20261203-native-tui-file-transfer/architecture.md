# 構造設計：通常TUIのファイル転送

## アーキテクチャ概要

[仕様](design.md)の操作を、通常TUI一回の起動、現在の選択、現在のタブWebSocketという三つの寿命に結び付ける。手元の読取子はTUI起動が回収し、利用者の転送と貼付は現在のViewerが進め、SSHの返信IDは実際に送ったWebSocketが回収する。

```mermaid
flowchart LR
    T["run_target<br/>TTY と FileSourceHost"] --> V["Viewer<br/>選択証拠・転送・各行の結果"]
    T --> F["同じ soda の読取子<br/>検査済み FD・有限 pipe"]
    V --> I["Interactive<br/>ファイル入力の予約と通常入力"]
    V --> H["現行 local HTTP<br/>一件の body / reply"]
    V --> W["現在の TabConnection<br/>SSH の file reply 枠"]
    I --> W
    H --> S["既存の認可・保管"]
    W --> S
```

## コンポーネント / モジュール

| 所有者 | 保持するものと境界 |
| --- | --- |
| `view.rs::run_target` と `FileSourceHost` | 通常の `ViewTarget::WorkspaceTab` だけに作る。子のプロセスハンドル、pipe、現在の一要求と回収状態を一つ所有する。 `tab::run` から `Viewer::drive`、`drive_ordinary` または `machine::drive` を通して現在の `Viewer::view` に借用させる。 `machine::attach_viewer` で作り直さず、接続し直す間も保持する。 |
| `file_source.rs` と `server/src/bin/soda.rs::main` | Linuxの内部引数に一致する場合だけ通常起動の分岐より先に子を実行する。親は自身の実行ファイルを絶対パスで起動し、環境を空にして専用stdio pipeを渡す。子は構文検査・FD固定・再検査・読取だけを行う。 |
| `view/tab/file_transfer.rs` と `view/tab.rs::Viewer` | 選択画面、送信許可、期限、束と一件ずつの進行、結果を所有する。現在のpaintとscopeの判断、`Endpoint`・`TabConnection`・`Interactive` への操作は既存Viewerで調停する。子やHTTPの返答は対象の束／行の一致を見て処理する。 |
| `connection/dropped_file.rs`、`connection/{machine,tab}.rs` | local HTTPのdriver・body・replyを一つの交換として所有し、SSHの能力広告を伝える。SSH側の送信と応答の照合は現在の `TabConnection` に置く。保管結果に使える応答を共通型へ変換し、別の接続・別の入力列から転送を開始する能力は持たせない。 |
| `input.rs`、`input/extended.rs`、`Interactive` | legacy/extendedどちらのキーも既存decoderで分類する。ファイル選択・確認・結果のキーを端末入力から隔離する。端末接続への入力順、一件のACK待ち、キュー容量は `Interactive` が一元管理する。 |

## インターフェース / データモデル

**手元ファイル。** `FileSourceHost` は `start(paths)`、`recheck(bundle)`、`read_next(bundle, row)`、`retire(bundle)`、回収確認を提供する。公開するのは一回限りの束ID、順序付きのファイル情報、有限ブロック、行番号付きの理由だけ。pipeはタグと有界の長さを持つ一往復とする。初回は8件以下・各4096 bytes以下のUTF-8パス、再検査は引数なし、読取要求は行番号。返答は宣言サイズの一覧、行／offsetと終端を示す最大256 KiBのデータ、一つのエラーのいずれか。空ファイルも終端の確認を返してからHTTP／beginへ進む。子は同時に最大8読取FDを保持し、要求順以外の読み出しを拒む。親のpipeは一要求の送出・読取位置を所有して、`select!` によりpollを中断してもフレーム途中の位置を失わない。親子に各一ブロック分を置き、子へ先行読取を要求しない。

**保管。** local HTTP交換は一件ずつ作る。Hyper bodyがデータを必要とするときだけ一件のpull要求を出し、Viewerが同じsource ownerから取ったブロックを一スロットで引き渡す。要求は一回未回答までで、空と最終ブロックにはsource自身の終端確認が必要。driverと応答を一括してpoll・dropし、HTTP用の独立した読み出しworkerを作らない。SSHはViewerが同じsourceへpullし、現在のlaneに送出余裕があるときだけ一ブロックを組み立てる。各書き込みの待ちは仕様の上限内、制御／frame／TTYと同じループで一回ずつ進める。`SaveOutcome` は検証済み `Saved(path)`、保存の失敗が確定した `Failed(reason)`、`Unknown(reason)`。通信の開始と保存可能になった境界を記録し、応答喪失と送出前の停止を区別する。

**WS相関。** `TabConnection` の共有 `request_id` を使い、送出開始前に物理WSへ `(request_id, bundle, transfer_id, kind)` を登録する。begin／最大4 chunk／commitはそれぞれの段階で排他とし、cleanupのcancelを含む上限は5。chunkの `kind` に期待する次offsetを持ち、replyを受けるまでbytesは保持しない。 `receive` でIDを認識し、現役ならタグ付きのfile eventにする。退役済みなら消費して次の受信へ進む。既にViewerへ渡したeventも束IDが無効なら破棄し、オーバーレイや選択処理の応答に使わない。退役IDは当該replyまたはWS破棄でのみ消える。TTLによる忘却を設けず、残っている間は次のSSH束を開始不可とする。cancelは元のWSに一度だけ送出を試み、その返答を通常入力再開の条件にしない。入力・管理・通常投影の既存pendingはそれぞれ従来の相関を持つ。

**選択と入力。** `FileTarget` はrealm、SSH物理route ID、タブWSのepochと接続ID、workspace/tab/pane/run、選択世代を持つ。画面へ入るときに捕捉し、送出直前に照合する。`FrameWitness` の同一性はこのうちscope/target/realm/接続を比較し、最新のpaintとそのsequenceのACKを要求する。bufferと入力modeはその時点の描画から得る。 `Interactive` に束IDを持つ8192 bytes分のjobを一件予約する。送出に移すと同じjobが `TabConnection::input` の通常の一件となり、同じACK待ちを使う。同じ所有の予約解放は後続の順序を保ち、所有の失効では既存の入力破棄と一緒に解除する。

**結果。** 行は未送信、確定失敗、保存結果不明、保存確認済みのいずれか。保存確認済みの行は個別に未貼付／貼付済み／入力結果不明を持つ。最長の完全な先頭列から作った一回の送出対象の件数を、入力を渡す前に固定する。送出開始後のACK成功・既知の拒否・喪失をその対象列だけへ反映する。入力予算外の行は未貼付のまま。旧束を切断画面や終了報告に載せる場合は件数・状態・理由だけを渡し、パスと入力予約を新Viewerへ持ち込まない。

## 処理フロー / シーケンス

1. **開く。** `handle_normal_outer` で物理readの境界を扱う。最初の境界がファイルを開くキーの場合、その前にある同じ所有者の通常キー／貼付だけを既存列へ順に入れ、末尾を隔離する。現在の `FileTarget` を開く要求に保持し、新しい通常入力の受付を閉じたまま既存列だけを送出する。開くキーより前に受理した通常入力を全件送出し、元runで未応答の入力が一件もなく、既存列が完全に空であることを確認してから、既存列を初期化する `pause_for_overlay` を呼び、`write_overlay` へ渡す。元の所有者または描画の検査が失敗すれば開く要求を退役させる。SSHの能力は開く時と送信時、読取子の枠は検査開始時に確認する。
2. **確認と復帰。** 選択状態で検査を要求し、FDを固定する。確認画面を描くたびに古い同read末尾・TTY内の未読・開始済み貼付／エスケープを隔離する。新しいreadの単独の確定キーから20秒を数え、`resume_paused_tab` で同じrunに戻る。同じ所有者を描画してACKした後、端末入力を再開する前に転送jobを予約する。全FDを再検査してから一件目を送る。
3. **送信。** 通常の `Viewer::view` でTTY、socketのframe/reply、絶対期限と送信の進行を仲裁する。ファイル送信は一度に一件。localはbodyの需要で、SSHはACKと送信枠で進む。両者とも現在の束に属する応答だけで結果を更新し、途中失敗で後続を止める。上限内の完全な先頭列を最新の描画modeで一回のpasteにし、paint・送信可否の最終確認時は受信済み／処理待ちの失効や取消を優先する。普通のキーは予約の後ろに入れ、マウスは保持しない。送信中の `prefix+f` は取消の境界とし、同read内の手前の有効な通常キーを保留に入れ、chordとその末尾を消費する。
4. **取消と交代。** 明示取消／期限、タブ・pane・run変更、切断・認証失効、別画面への移行を同じ転送終了処理へ集める。終了処理が先に成否・不明を記録し、追加のsource要求・パス送出を止め、HTTPまたはSSHの保留を片付ける。paste送出後の取消操作は既存のACK待ちを維持する。同runで保持できる通常入力は最新paint/ACKの確認後に進める。物理接続や選択が変わる場合は旧入力を破棄する。 `suspend_for_switch`／`reconnect`／`display_tab` と、`Viewer::view` を抜ける際の普通／machine両driveで先に処理し、Viewerの分解や接続差し替えに任せない。
5. **回収。** 正常読取の最後のsource終端を検査した後、検査/読取失敗の理由を受け取った時点、確認画面から一覧へ戻る遷移時点で、**sourceだけをretire**する。source_retireはpipeを閉じて子のkillを開始し、子内の全FDを閉じる。これはsource要求の終了であり、転送束IDの失効やWS file laneの応答破棄を意味しない。正常時の転送束は未受領のHTTP保存応答／SSH commit応答、続く貼付応答と結果の確定まで有効に保つ。読取失敗時も転送側で保存結果の判定と既知の先頭列の扱いを完了する。取消・選択失効は転送終了処理で別に束を失効させ、その中から同じsource_retireを呼ぶ。正常完了後のパス貼付/結果表示は既に得た結果だけで続け、sourceの実waitには依存しない。一覧へ戻る場合はパスの草稿だけを残してFD/metadata候補を破棄し、次の検査では新しく固定し直す。 `FileSourceHost` は実際にwaitが済むまで同じ枠を保持し、pickerや再接続から戻った後に次の開始要求があれば回収済みかを検査する。終了経路では接続とpipeを閉じ、`run_target` の既存TTY復元を通してから子をwaitする。描画や利用者向けの期限を子のwaitに依存させない。

## 設計判断

- **三つの寿命を既存の境界に合わせる。** Viewerと一緒に読取子の枠を作り直すと、接続交代で中断不能I/Oの枠を増やせてしまう。逆にViewerの操作をTUI全体の所有にすると、古いrunへ送出できる時間が延びる。物理WSの相関だけは画面より長く残ることがあるため、`TabConnection` 内に保持する。
- **sourceのpullと端末inputの予約を使う。** push型read先行キューとファイル専用PTY経路を増やすと、local/SSHのbackpressure、取消時の保留、既存frameのACKと入力順を別々に管理することになる。既存入力列を入口にし、宛先の状態と有限枠を通信側で扱う。 [D3–D6](decisions.md)

## tasks への申し送り

| 順序 | 一つのタスクにまとめる差分 | 点検 |
| --- | --- | --- |
| T1 | 通常の `soda` 配布物の内部読取入口、FD検査・区切ったpipeと回収、local streaming HTTPと現在のSSH WSの相関・能力。限定したclient／transport試験で境界を立証する。 | 独立taskcheck |
| T2 | 通常TUIから選択・確定・取消・結果・通常入力までを結線する。両起動、machine／ reconnectをまたぐsource所有、mode/paint、入力順と失効が対象。 | 独立taskcheck |
| T3 | 隔離した実TTY／実OpenSSHで実経路と負対照を検証し、利用手順を記載する。既存経路の回帰検証とコミット済み正式スモークへつなぐ。 | タスク間のcrossで確認 |
