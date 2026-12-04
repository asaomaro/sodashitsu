# 仕様 — 連携グラフから新しいペインを追加する

## 概要

Linux ローカルの連携グラフから作業先と種類を選び、内容を確認してペインを追加する。Web と TUI は同じ操作を送り、グラフの既存サーバー処理が作成、起動、任意の監督線、担当名の結果を返す。Web では画面を閉じても、同じ通常ログインの間は操作の結果を再照会できる。

## 設計方針と対象範囲

- `crates/protocol/src/graph_pane.rs` と `crates/server/src/runtime/{ws/graph,operator_requests/graph,panes/operator_jobs}.rs` の現在の追加経路を使う。既存の `GraphJob` が作成・起動・監督・初回の命名観測を所有し、ledger が操作結果を保持する。
- `crates/server/src/runtime/agents/names.rs` と `panes/{agent_names,owner/observation}.rs` の名前空間と観測採用を使う。通常 CLI の shell 内起動は接続と入力のライフサイクルを持つ。グラフの直接起動では受理済みジョブの `CallerGrant` と新しい run を使う。
- Web は `web/src/client.ts` の graph request lane、`WorkspaceSession.vue` の追跡と既存端末選択、`LocalGraph.vue` の追加ダイアログを使う。TUI の `view/tab/graph/forms.rs` と `connection/tab/graph.rs` を共有契約に揃える。
- 既存の所有と依存方向で実装できる。増えるワイヤは二フィールドで、下記の状態表からそのまま実装と検証を分けられる。独立した architecture 工程を必要とする構造変更はない。

## 依拠する既存の事実

- 候補 UUID とスタンプ、同じ通常ログインの保留候補一件、受理済み request の同一性、試行番号付きの続行は `operator_requests/graph.rs:33,142,199,288,785,873,942`。新しい pane/run UUID の採番、保存、Commit、Install は `panes/operator_jobs.rs:308,954,1076,1158,1260`。監督者の指定と保存は pane UUID の現在の terminal 集合を使う（同801）。
- `crates/protocol/src/agent_names.rs:19` が担当名の正典。`agents/names.rs:121,233,328` は確定行と有効な予約を同じ mutex で保護する。`panes/owner/observation.rs:825,862` で現行 run の前景と process image に基づく名前を採用する。`crates/pty/src/linux/observation.rs:133` は PTY root との前景の関係を確認する。
- `panes/agent_names.rs:12,41` に有界観測と確定済み名の更新がある。グラフの背景サンプリングは配送の対象に限られる（`panes/hub.rs:935,948`）。未監督の新規ペインの命名も成立させるには初回採用をジョブから起こす。
- 同じログインで物理接続を変えても receipt を照会できる。receipt は boot/operation とログイン owner に結び付く（`runtime/caller.rs:9,48`、`operator_requests/graph.rs:271,1026`）。Web グラフの表示世代はフォームの寿命を超える操作追跡とは目的が異なる（`WorkspaceSession.vue:1555,1750,1816,1920`）。既存グラフ内での modal、IME、focus の根拠は [調査の比較](research.md#uiパターンの一次比較root) と [一次照合 P9](primary-notes.md)。

## インターフェースと結果

四つの既存メソッドを使用する。すべて通常認証・現在の local 接続に限定し、一接続一つの既存グラフ枠を共有する。送受信の JSON フレームはメソッドごとに8 KiB以内とし、本文も閉じた型として検証する。既存の通常グラフの読み取りにはその読み取り用の上限を使用する。

| メソッド | 入力と使い方 |
| --- | --- |
| `graph_pane_options` | 現在の `workspace_id`、`tab_id`。応答の `boot_id`、`operation_id`、`anchor_pane_id`、`target_stamp` と重複のない固定種別一覧をその候補の組として保持する。shell は常に選択肢に含める。 |
| `graph_pane_add` | 候補と同じ workspace/tab、anchor、stamp、boot/operation、既存の `kind`、`name`、`supervisor` に、必須の nullable `agent_name` を加える。`name` はペイン表示名で現行と同じ1–1024 UTF-8バイト・制御文字不可。`agent_name` は shell で `null`、担当で `null` なら自動、文字列なら `AgentName`。空文字は画面で `null` に変換する。空白だけの文字列を自動名に読み替えない。`supervisor` は選んだ端末 pane UUID または `null`。 |
| `graph_pane_receipt` | 記録済みの `boot_id` と `operation_id`。最新の receipt を読み取る。 |
| `graph_pane_continue` | 同じ boot/operation と、現在の確定失敗 receipt の `expected_attempt`。追加先、名前、種類、監督を編集する項目はない。 |

従来の receipt に必須の nullable `name_result` を加える。JSON のタグ、フィールド数、UUID、列挙値、現行の `phase/location/reason` の整合を Rust と Web で検査する。`Receipt::valid` は構造の検査を担い、`bound` に run UUID を要求する。名前結果がある場合、`Creating` と `Starting` は `pending`、`Rejected`、`StartFailed` と run 未確認の `Unknown` は `failed` を要求する。run が既知の段階では名前の三つの状態を取り得る。

receipt 自体に種類は含めない。ledger は保存した `AddRequest.kind`、TUI と Web は凍結して保持した同じ要求の `kind` に照合する。この照合で shell は `name_result: null`、担当は以下のいずれかを要求する。名前が返る場合は明示指定と同一、または自動名の形式に従うことも検査する。add の最初の返答、続行と再照会の返答のすべてで、boot/operation、対象 workspace/tab、既知の pane/run と試行順を照合する。server fixture と厳密なメソッド利用箇所も同時に新しい形へ揃える。

| `name_result.status` | 必須フィールドと意味 |
| --- | --- |
| `pending` | `name: AgentName \| null`。候補名がまだ未確保なら `null`、確保後は予約中の名前。 |
| `bound` | `name: AgentName` と `agent_id: UUID`。receipt に run があり、その run で観測が採用されたことを示す。 |
| `failed` | `name: AgentName \| null` と `reason`。理由の列挙は `name_conflict`、`capacity`、`deadline`、`unauthorized`、`start_failed`、`start_unconfirmed`、`run_changed`、`wrong_engine`、`unobserved`、`internal`。名前は指定済みまたは一度選んだ名前を示す。現在の担当への割当状況は既存の観測表示から読む。 |

OS 起動と監督の `Phase` は現行どおり。`Creating` に location はなく、`Starting` に保存済み pane があり、`Supervising` と `Ready` にインストール済み run がある。`StartFailed` は保存済み pane、`SupervisionFailed` はインストール済み run を保持する。`Unknown` は既知の location を保持できる。`Rejected` と `StartFailed` の担当名は確定失敗を返す。既知の run があるときは監督の結果と独立して名前が未確定、確定、失敗のいずれにもなり得る。`Ready` は OS 起動と指定した監督線の保存の結果で、端末の入力待ちやモデル状態は既存観測が得たときだけ表示する。

明示名の競合を返すため `Reason::NameConflict` を追加し、ワイヤ値は `name_conflict` とする。`Rejected` または `StartFailed` の必須の `reason` にこの値を入れ、`name_result` は同じ理由の `failed` を要求する。競合した名前のまま spawn した結果や shell の receipt とは組み合わせられない。Rust・Web・TUI の厳密なデコーダーと理由表示を同時に更新する。

完了条件は `phase ∈ {Ready, StartFailed, SupervisionFailed, Rejected, Unknown}` かつ `name_result` が `pending` でないこと。shell の `null` は名前の完了条件を満たす。サーバーでの `GraphJob.finished` の設定、ledger の完了時刻・失効・同一 owner の次の add または continue の受理、TUI/Web での新規追加・確定失敗の続行可否はこの条件を使う。`Ready` や `SupervisionFailed` が先に得られたときは段階だけ公開し、名前が未確定の間は既存の終端処理を呼ばない。サーバーが完了を記録できた場合にだけ `finished` に進む。照会そのものが不能な Web の場合は後述する新しい追加の明示操作を用い、サーバーの受理判定は変わらない。

同一 attempt の既知 location と run は消したり置き換えたりしない。段階と名前の進行を別々に比較し、遅い応答で terminal phase や名前の確定・失敗を未確定へ戻さない。次の attempt に移るときは location の不変性を確認する。再照会は同じ owner の別接続で処理が進んだ最新値を受け取るため、中間の確定失敗や命名の完了をすべて観測していることは要求しない。続行操作を送る条件と、現在値を読み取る条件を区別する。起動の再試行で新しい run が一度だけ現れ、監督の再試行では同じ run と命名結果を使う。

## 振る舞いの詳細

### サーバーの受理と命名

1. `graph_options` は現在の対象と PATH から候補を発行する。add で候補を消費する前に通常接続、ログイン、stamp、種類を確認する。受理済みの同一要求は現行 ledger から結果を返す。名前を含めて内容を変更した要求は別途発行した候補から確認し直す。
2. agent の場合、新規または同じ pane での起動続行で用意した workspace/pane/run と今回の attempt に名前を予約する。新規なら `reserve_operator_pane` の pane/run 採番後、構成の永続化前に行う。続行なら `graph_resume_reservation` が確認した同じ pane の新しい run に対して行う。期限内の予約と確定行を既存 `Names` mutex で検査し、明示名衝突は `name_conflict`。新規で競合した場合は `Rejected`、既存 pane での起動続行で競合した場合は `StartFailed` とその pane UUID を返す。いずれも当該試行の spawn は実行しない。
3. 自動名は `<AgentKind::as_str()>-1` から昇順で検査し、最初の空きを同じロックの中で確保する。最大 `2 * MAX_PANES + 1` 候補を検査する。確定行と予約がそれぞれ現行の上限内にあり、利用可能な予約枠がある場合に空き名が見つかる上限である。閉鎖済み run と期限切れ予約の既存 pruning は予約前に使う。同時の改名、CLI の初期名、別ログインからの graph add が同じ名前を取得できない。予約枠や名前空間の容量、期限、失効は相応する結果を返す。
4. 保存・spawn・install は既存の `GraphJob` を維持する。予約は確定失敗、install の結果不明、ログイン失効、run 終了、期限のいずれでも解放され、観測の結び付けを許可するのは確認済みの install からだけ。予約の ID は試行ごとに一意とし、古い観測や後始末が次の予約を変更しない。spawn の結果が不明で install の証拠がないときは `start_unconfirmed` とし、受理済み処理の `Unknown` を保持する。
5. install 確認後に予約を実 run の `NameBindingRun` で有効にし、観測採取の下限時刻を置く。既存の held observation を使い、開始後の採取、正確な workspace/pane/run、期待する種類、run が支配する現在の前景と process image を検査する。名前予約が使う採用権限は `ConnectionGrant` と `CallerGrant` の内部 enum とし、通常の shell 内起動には現在の `ConnectionGrant::publish`、グラフには `CallerGrant::with_held_login` を使う。採用の順序は既存の `Target::with_current` による Source guard → 名前予約側の grant publication → `NameBindingRun::lock_current` → `Names::bind_start`。この間に await、IO、取り外した process image pin の drop を入れない。確定した名前は現行の `Named` 行として更新・失効する。別担当や後続 run には付けない。
6. agent の初回観測と監督線の保存は同じ受理済み job の下で進め、片方をもう一方の成功条件にしない。既存の20秒の job 期限内で、初回観測は install 後最大5秒。既存の観測 admission と per-run 間隔を用い、`Busy`、開始直後の未検出などの観測だけを期限内に読み直す。違う種類を確認したとき、対象が変わったとき、期限までに採用できないときに命名を失敗として確定する。接続断から独立して所有し、通常の再接続で観測を起動し直さない。観測 IO の中断と後始末は既存の worker/観測 owner に従う。監督だけの続行は予約・観測・spawn のどれも再実行しない。
7. グラフ側の予約 ID は `GraphJob` が保持し、通常の期限掃除はその行を削除しない。期限を過ぎると名前の占有と観測採用からは外れる。通常終了と `GraphJob::drop` は同じ採取処理を使う。当該試行の `Bound` / `Failed` を `Names` ロック内で読み取る。未確定のまま採用を終える場合は同じロック内で事実に応じた `Failed` にし、名前を解放する。結果をロック外で同じ attempt の ledger に記録してから、予約行だけを削除する。これにより記録前に drop しても結果を取り直せ、記録後に drop しても採取済みの行を片付けられる。確定済みの `Named` 行は残す。drop では既に確定した phase・location と ledger に公開した命名結果を保ち、未確定の phase だけを既知の location を伴う `Unknown` に進める。`Rejected`、`StartFailed`、run 未確認の `Unknown` へ進む場合は、担当名の失敗も同じ ledger 更新で反映する。ledger の記録自体が失敗した場合は現行の runtime fault を使い、予約行を片付ける。

名前確定失敗だけから起動や監督の続行ボタンは出さない。通常の担当名操作を通じて、利用者が後で観測済みの担当を改名できる。

### Web の入力、確定、結果

- グラフのヘッダーに「ペインを追加」を設ける。現在の通常選択が候補内ならその workspace/tab を初期値とし、なければ選択可能な先頭を使う。候補の出所は通常の workspace/tab 構成で、描画位置や未配置リストに限定しない。同名の場所や監督者には短い UUID を添える。監督欄は同じグラフの現在の端末を pane UUID で表示し、初期値は「なし」とする。
- workspace/tab を変えた時点で旧候補・候補に依存する選択・確認画面を無効にする。graph request lane で同時に一件ずつ取得し、待ち行列では中間の変更を送らず最新対象を要求する。帯域やエラーのために候補が取得できない間は確定できない。成功は現在のフォーム世代・対象 UUID・接続の組にのみ適用する。
- 入力は追加先、種類、ペイン表示名、担当選択時だけの担当名、監督役。担当名欄に現行の文字規則と空欄時の自動を示す。shell に切り替えたら担当名を外す。「内容を確認」で表示名・担当名の指定または自動・監督先と対象の snapshot を凍結し、読み取り専用で表示する。「戻る」で編集に戻る。「追加する」だけが送信を予約する。確定前の取消ではフォーム入力と未送信候補取得を破棄する。
- 結果では「ペイン作成」「起動」「監督線」「担当名」を段階に応じて表示する。監督なしと shell の命名欄は省略できる。送信後は「閉じる」と表記し、処理自体を取り消さない。「結果を確認」は現在の receipt を取得し、進行中の表示だけ有界間隔で readback できる。対象の receipt と物理接続の世代が一致する間だけ表示に反映する。保存済み pane を得たらグラフを一度更新し、名前の確定と監督線の確定後も必要な readback を促す。表示世代が切れたときは次にグラフを開いた時点の通常 read を使う。
- 「端末を開く」は、既知の workspace/tab/pane を `selectGraphPane` で現在の state と照合して移動する。停止済みでも現在同じ pane があれば開ける。過去の run の結果は履歴として表示し、現在の表示は既存の端末と観測から取得する。移動先がなくなった場合は理由を表示し、他の pane を選ばない。

### Web の操作保持と再照会

- `WorkspaceSession` に、その通常ログインで最後に確定操作に進んだ一件の凍結 payload、boot/operation、既知の receipt、直近の mutation の送信状態を保持する。フォームの mount と `graphOpen` から寿命を分け、通常の物理 WS の更新でその記録を保持する。画面を閉じると draft・focus と表示の readback timer は破棄する。送信済み結果は操作が現在なら内部の記録に採用できるが、古いフォームを開いたり focus を動かしたりしない。ログアウト・認証失効・ローカルセッションの破棄で記録を外し、別 machine/server/login に引き渡さない。ページ全再ロードを越える保存は D3 の対象外。
- 送信直前の current 検査と、送信成功が観測された時点を既存 `graphRequest` / `control` で区別する。送信前に閉鎖した待ち行列の mutation は送らない。送信を試みた例外、送信後の切断・期限・相関異常は結果不明として保持する。`stale_connection` だけで未送信とは判断しない。read と mutation を既存のグラフ枠で直列化し、通常制御の送信枠は送出後に解放する。graph pane 操作のブラウザ期限は TUI と同じ12秒を使用し、結果不明から自動で mutation を送り直さない。
- 確定操作の送信後にグラフを閉じた場合は、次に「追加の結果」から記録を開いたときに現在の通常接続で照会する。同じ boot/operation と試行を検査し、既知の pane/run を保持する。進行中または結果不明の表示に続行ボタンは出さない。`NotFound` は「結果を照会できません」と表示する。実際に送信していない証拠として扱わない。
- 最新の確定済み失敗だけに「起動を続ける」または「監督線の設定を続ける」を出す。監督失敗と初期名の進行が重なった間は確定名の観測が進むため、続行できるまで読み取り状態を維持する。続行の返答が不明になった後は、送った `expected_attempt` より進んだ receipt を得るか、サーバーから同じ要求が受理前に拒否されたと確認できるまで、その mutation を再送できない。以前の失敗の readback は、別接続の旧要求が未到達または不実行と断定する材料にならない。
- 結果表示から通常の追加へ戻る操作は「新しい追加」と明記する。処理中は待つ。結果の照会不能が残る場合は既知の結果を表示し、利用者が明示的に別の追加へ進み最終確認をするまで次の mutation を送らない。新規フォームに旧 payload を転記せず、旧操作を続行する操作と区別する。同じ画面に同時に保持する確定操作は一件とし、新しい add が送信可能になるまで旧 receipt を置き換えない。

### キーボードと入力の境界

グラフ内に既存 modal と同じ `showModal` の追加画面を開き、見えるラベルを付けたネイティブの select/input/button を使う。最初は追加先、確定画面では要約見出し、結果表示を開くと結果見出しへ focus を移す。Tab/Shift+Tab は最前面の画面に留まり、矢印は select の選択、Space/Enter はフォーカスしたボタンで動く。テキスト入力の Enter は送信しない。IME の成否を `isComposing`、229、必要な composition 状態で判定し、確定中の Enter/Escape で確認や閉鎖を起こさない。

Escape と可視の「取消」または「閉じる」は最前面の画面に作用する。閉鎖時はそれを開いた追加/結果ボタンへ、使えなくなった場合は現在のグラフの更新へ focus を返す。外側クリックでは親グラフを閉じない。modal の背景 inert と現行の管理画面の入力ガードを使い、キー・貼付け・ホイール・ポインタは背後の配置・カード選択・PTY に渡らない。アクティブな配置 draft/線管理と追加画面を同時に開かず、終了後は既存のグラフ操作と選択を復帰する。focus の非同期変更は表示世代を照合する。

### TUI

同じ候補取得、別々のペイン表示名と担当名、最終確認を既存の追加フォームに揃える。shell では担当欄を出さない。表示名と担当名にそれぞれ現在の制約を適用する。結果の名前・理由と続行条件を Web に合わせる。既存の送信前取消、外側の操作記録、現在の受理済み receipt と再接続、通常の PTY 選択を使う。

## 異常系

| 条件 | 利用者に残す結果 |
| --- | --- |
| 対象/stamp/種類/保留候補が変わった | 未受理と確認できる明示拒否なら候補を取得し直す。再確認まで追加要求を送らない。 |
| 無資格、失効、容量不足、明示名重複 | 現在の権限と停止段階を表示する。すでに保存した pane や確認済み run は結果がある限り残す。重複名は別名に変更しない。 |
| 保存または spawn の確定失敗 | pane が保存済みなら位置を保持する。現行の続行対象なら利用者の明示操作で同じ pane を検査・起動する。既知未保存または結果不明を続行と混同しない。 |
| 監督失敗、命名失敗 | 既知の run を保持する。監督だけなら同じ run で保存を続行できる。名前の失敗は独立表示し、OS の再起動を起こさない。 |
| mutation の送信結果不明、期限、古い応答 | 送信した可能性のある操作と既知の pane/run を保持し、同じログインから receipt だけを照会する。旧対象や別ログインに画面上の結果を適用しない。 |

## 受け入れ基準との対応

- AC1: 通常 Web の workspace/tab state と `graph_pane_options` を入力とする。配信 DOM の対象変更、実サーバーの候補、ブラウザが送る UUID/stamp、旧候補が確定できないことを観測する。
- AC2: DOM/TUI の表示名と初期名、隔離 PATH の固定種類 fixture と既存 `Names` の競合を入力とする。明示名・連番・TTL・同時占有・現在の観測結果を確認し、他の名前や pane label に影響しないことを実 WS と配信 DOM で観測する。
- AC3: 確認した frozen 要求、実 PTY と現在の監督 pane を入力とする。送信回数、正確な pane/run、任意の線、表示する各段階を照合し、モデル状態の主張がないことを観測する。
- AC4: receipt の workspace/tab/pane UUID と、実 PTY からの担当観測を入力とする。現在のグラフのカード、同じ端末への移動、端末出力、担当種類と名前の表示を配信 DOM で観測する。
- AC5: 確定した spawn/監督失敗と、受理後に応答を失った操作を入力とする。再照会、同じ pane で一回の明示続行、監督失敗時の run 不変、未知や古い attempt で mutation が再送されないことを実 WS とブラウザで確認する。
- AC6: 別ログイン/無資格、候補または run 変更、同時/名前競合、切断・閉鎖・期限を入力とし、現在の owner と UUID にしか結果を反映しないこと、保存済み事実を保持すること、期限切れの予約が後から bind しないことを確認する。
- AC7: 実 TTY の既存 shell/担当追加・失敗からの続行、既存 Web の配置/リンク/ペイン選択、隔離 state での再起動を入力とする。通常の追加操作と新規 pane の UUID/表示名は確認でき、過去の run や初期名は再接続されないことを観測する。
- AC-I1: グラフの追加ボタン、送信前の Escape、送信後に閉じて再表示するブラウザ操作を入力とする。前者は mutation が送られず、後者は同じ操作を照会することを DOM と送信フレームで確認する。
- AC-I2: 候補の閲覧、確認画面に進む操作、取消または最後の「追加する」を入力とする。取り消した場合は split/spawn 要求がなく、最後に押した場合だけ凍結した内容を一回送ることを確認する。
- AC-I3: Tab/Shift+Tab、矢印、Space、Enter、Escape と IME composition のブラウザ入力を使う。選択・確認・取消・照会をキーで完了し、IME 操作で送信・閉鎖しないことを観測する。
- AC-I4: 追加と結果の opener、対象変更や閉鎖後に届く遅延応答を入力とする。入力起点/妥当な戻り先を観測し、遅延結果が画面や focus を復活させないことを配信 DOM で確認する。
- AC-I5: 開いたフォームへのキー・貼付け・ホイール・ポインタを入力とする。`pane_input` や配置の送信、背景カード選択が発生せず、終了後の通常操作が使えることをブラウザ側で確認する。

既存の `runtime/ws/graph/tests.rs:2719,2821,2925,3006` と `runtime/panes/tests/agent_start_ws.rs:98,197,269,306`、Web の `client.test.ts:2515` と `graph-local.spec.ts` / `graph-links.spec.ts`、実 TTY の `scripts/smoke_terminal_agent_graph_state.py:66`、名前の `web/tests/agent-names-ui.spec.ts:22` と `web/tests/harness.ts` を起点にする。変更した owner/契約の限定試験を実装中に使い、実 UID と私有 HOME/state/PATH での配信 DOM・実 PTY・再起動を含む結合は、コミット済みの別 worktree で一度行う。対象 module と利用操作に絞り、既存手順で重要な所有の taskcheck、契約の cross、独立最終レビュー、修正差分の再レビューを行う。
