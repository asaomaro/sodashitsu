# 仕様　通常TUIで同じタブのペイン配置を調整する

## 概要

Linuxの通常TUIで `Ctrl+B A` から配置操作を開く。現在のペインを起点に、指定した相手との入替え、辺への移動、確認付き置換、または直近の境界調整を行う。開いた時点のタブ構成・保存フォーカス・全端末実行を固定し、確定した一件を既存のペインアクターが適用する。操作後は存続した端末の画面を描画し、ACK後に照合してから入力を戻す。

## 設計方針

- `Begin → Prepare → Apply → Verify` のprivate local経路を既存のアクターと通常TUIに加える。Beginの観測値を編集中保持し、Prepareは変更計画、Applyは一件の適用、Verifyは観測値の照合を担当する。PrepareとApplyで同じ予定木を求め、適用後の実状態も照合する。アクターに編集セッション台帳を持たせず、既存の直列処理と現状態の比較を用いる。
- フォーカスは画面の選択、PTY入力先、永続化されたグローバルフォーカスに分ける。選択した停止ペインを表示で識別できるようにし、停止中は入力先を持たない。
- 配置操作は一つの入口にまとめる。長い一覧は既存の機器選択と同じ上下操作・選択追従スクロールを使う。リサイズは方向操作で下書きを作り、Enterで確定する。旧版の方向・刻み・限界を採り、取消できるよう適用時点を変える。

## 対象範囲

- ドメインの木編集は `crates/domain/src/operations.rs` と `crates/domain/tests/operations.rs`。既存のvalidateとlayout digestを使う。
- local wireとアクターは `crates/protocol/src/local_tui.rs`、`crates/server/src/runtime/{http.rs,http/pane_arrangement.rs,panes/{mod,hub,topology,pane_management,pane_arrangement}.rs}`。既存側から指定ペインのslot観測を薄く共用し、配置の証明と編集計画は `pane_arrangement.rs` が持つ。
- TUIは `crates/tui/src/{input,interactive,view,connection}.rs`、`connection/{tab,pane_arrangement}.rs`、`view/tab.rs` と `view/tab/pane_arrangement.rs`。既存の描画・接続復帰・入力の共通手順を使う。
- 契約・競合の試験は `crates/server/src/runtime/bridge/local_tui/tests.rs` と新設の `tests/pane_arrangement.rs`。TUI試験は各担当module。実TTYは新設の `scripts/smoke_terminal_pane_arrangement.py`、固定binaryの入口は `scripts/smoke` と `.aidev/config.yml`、利用手順は `docs/tui.md`。

## 依拠する既存の事実

- 木の意味とサイズは [research F1〜F6、F16](research.md)。Rustの `operations.rs::{remove_leaf,split_leaf,resize,set_focus}` は既存の木編集を持つ。`set_focus` は別ペインへの拡大を解除し、`validate.rs::{entity,layout}` はIDの一意性と木を検証する。`SessionDocument::new` が適用前の構造を検証する。比率のJSONは現行の `crates/domain/Cargo.toml` と `crates/protocol/Cargo.toml` の `float_roundtrip` を使う。
- 保存・PTY所有は [research F5〜F6、F10〜F11](research.md)。`panes/topology.rs::{plan_edit,apply_change_report,protected}` が構造とアプリ／ビュー束縛を確認し、`Change.added/removed` が起動・停止の対象を決める。`panes/hub.rs::authenticated_job` は処理を実行後に応答する。`runtime/lifecycle.rs::ConnectionGrant` は認証済みセッションと生きたWSへのgrant。`runtime/http.rs` の公開構造編集は `sodashitsu_domain::Edit` を直接デコードする。
- 表示の選択と復帰は [research F7〜F13](research.md)。`view/tab.rs::{focus_next,display_tab,redraw,resume_input}` は局所選択・描画・入力許可を扱い、`connection/tab.rs::{TabSelection,TabRestore,connect_tab,read_tab_state}` はレイアウト、可視run、WS世代の照合材料を供給する。`view/tab/pane_management.rs::finish_pane_management` は候補描画・ACK後の最終verify、`input.rs::discard_input` と `interactive.rs::guard_physical_close` は入力隔離の先例。
- 実TTYと重みは [research F14〜F15](research.md)。`scripts/smoke_terminal_pane_management.py::{selected_receipt,launch_split,gates,fixed,remote}`、`scripts/smoke_terminal_workspace_management.py::one_outer_read` を観測の起点とする。

## インターフェース / データ構造

`POST /api/v1/terminal/arrange-pane` をLinuxの `local_terminal_router` にだけ登録する。既存セッション、Host/Origin検査、`soda-connection-id` のlive grantを使う。要求・応答の上限を128 KiBとし、通常statusの上限は既存値に従う。以下はJSONの形。操作・結果・intentの種別はタグを必須とする。

```text
Screen = { workspace_id, tab_id, selected_pane_id, layout_digest,
           visible_runs: DisplayedRun[], input: DisplayedRun|null, saved_focus: Focus|null }
Witness = { screen: Screen, edit_connection_id: Uuid, observed_digest: Digest }
Peer = { pane_id, label: string|null, running: bool, visible: bool }
Boundary = { split_id, axis: "right" | "down", ratio: number }
Intent = { kind: "swap", peer_id }
       | { kind: "move_edge", peer_id, edge: "left" | "right" | "up" | "down" }
       | { kind: "replace", peer_id }
       | { kind: "resize", split_id, ratio: number }
Plan = { before: Witness, intent: Intent, split_id: Uuid|null, after: Witness, plan_digest: Digest }

Request = { op: "begin", screen: Screen }
        | { op: "prepare", before: Witness, intent: Intent }
        | { op: "apply", plan: Plan }
        | { op: "verify", expected: Witness }
Result = { op: "begun", before: Witness, source: Peer, peers: Peer[], boundary: Boundary|null }
       | { op: "prepared", plan: Plan }
       | { op: "no_change" }
       | { op: "applied", after: Witness }
       | { op: "verified" }
Reply = { status: "ok", result: Result }
      | { status: "rejected", code: "invalid_input" | "unauthorized" | "target_changed" | "busy" }
      | { status: "outcome_unknown" }
```

- `Digest` は32 bytes。 `DisplayedRun` と `Focus` は既存のUUIDの組を使う。全レコードは未知フィールドを拒否し、nullableの欄も存在を必須とする。nil・重複UUID、64件を超えるrun／候補、scope不一致、異なる種別の結果を拒否する。 `visible_runs` はpane UUIDの昇順で、同一pane・runの重複を許さない。 `input` は選択paneに対応するその集合の要素、または選択paneの稼働runが無い場合のnull。 `saved_focus` は別scopeの場合もその値を束縛する。
- `edit_connection_id` はBeginを行った元WSのnon-nil接続UUIDで、before/afterで同じ値を保持する。Prepare/ApplyではこのIDと現在のgrant IDを一致させる。Verifyは現在のlive grantで認証し、期待値に含む元IDを使って再観測するため、候補WSからも照合できる。`observed_digest` はdomain分離したSHA-256で、この元ID、scope、workspaceのcwd・project・active tab、現行の完全なタブ値、保存グローバルフォーカス、タブ内の全端末slotの `(pane_id, run_id|null, active)` のUUID昇順表を束縛する。現行タブ値はフルラベル、ビュー束縛、分割UUIDと比率、拡大状態を含む。`saved_ms` は比較の外にし、画面側の `layout_digest` は既存の計算を使う。可視集合は木と拡大状態に従うlive slotの射影で作る。「全元run」はBegin時に同じタブの各端末が持つ元のrun全件を指し、開始元ペインのrun一件とは区別する。
- `peers` は同じタブの元以外の全端末を葉順で返す。アプリは木と証明に残る。 `source/peers.label` は表示用に制御文字を空白へ置き換えてからUTF-8境界で256 bytes以内に制限する。保存ラベルには実値を使う。64件の表示名でも最大16 KiBのラベル本体に収まり、UUID・run・digestとJSONエスケープを含む最大形を128 KiB以下と試験する。
- `Plan.split_id` は辺移動だけ非null。Prepareが `new_id()` で生成し、Applyは同じ値を使う。 `plan_digest` はdomain分離したSHA-256で元のgrant ID、before、intent、split ID、afterを束縛する。権限は既存grantとアクターの再検証から得る。Plan中のIDやdigestを成功の根拠として単独で信用しない。

## 振る舞いの詳細

### 開く、選ぶ、確定する

1. 通常TUIが元の画面を描画済みで、既存の投影が安定している状態から `Ctrl+B A` を受ける。元は局所active、配置操作から戻った明示的な停止選択、拡大pane、既存の初期paneの順に取る。そのうち可視の端末で、元の局所入力先と照合できる場合に進む。 `Screen` はこの時点の `TabConnection` のscope・layout・保存focus・可視runと局所選択から作る。元WSを保持し、入力gateを立ててからBeginを送る。
2. Beginは元Screenと照合して全slotを観測する。レスポンスを検証してbeforeを固定してから選択画面を開く。Begin中に取消を要求されたらread-onlyの応答まで待ち、証明済みのbeforeへ復帰する。Beginが失敗しbeforeを得られなければ操作を送らず、入力先を証明できない旨を案内して外側TTYを復元する。
3. 操作一覧は入替え・移動・境界調整・置換を上下または `j/k` とEnterで選ぶ。相手一覧は短いUUID、表示名、停止／拡大で非表示の印を表示し、同じ上下操作で全行へ届く。移動では矢印または `h/j/k/l` で辺を選ぶ。相手選択用のEnterや辺選択キーだけではApplyを送らない。相手なし・直近分割なしの操作は選べず、理由を表示する。
4. 境界調整はBeginの親分割を下書きに取り、矢印または `h/j/k/l` ごとに現在値と予定値を表示する。直近の親分割と軸が同じ方向だけ、右・下は第1子の比率を0.05増やし、左・上は0.05減らして0.05〜0.95に収める。異軸と端で変化しない操作はその旨を表示する。Enterで最終下書きのsplit IDと比率をPrepareに送る。元と同値ならアクターが `no_change` を返し、その場で確認したbeforeへ戻る。方向の合計値から下書きを再構成する経路は設けない。
5. Prepareの結果を検証して最終確認を描画する。入替え・移動・境界調整は新しい読み取りのEnterで確定する。置換は閉じる側の短いUUID・名前・稼働有無と、移す側がその位置に入る旨を示し、描画後に別の物理読み取りとして届いた単独 `y` で確定する。Esc・Ctrl+Cは未確定の全段で取消、置換では `n` も取消。Enter、貼り付けやマウスからは置換を確定できない。取消はApplyを送らずbeforeを照合して戻る。

### アクターの変更計画と適用

- Begin、Prepare、Applyは元WSの接続grantを使う。各操作で現行のdocument、全slotと画面射影を観測し、Beginから持っているbeforeをPrepareとApplyの両方で再計算して一致させる。相手を選んでいる間の非表示run交代も新しいbeforeに取り込まず拒否する。Prepareは `State::plan_edit` で得たdocumentに、beforeのslotから閉じる対象だけを除いた値を合わせてafterを計算する。命令、発行済みsplit ID、after、grant IDから作った値をクライアントに返す。
- 入替えは葉のpane IDだけを交換する。移動は元の葉を外して片側を失った分割を畳み、相手の葉を包む0.5の分割を挿入する。左・上は移す側が第1子、右・下は第2子。予約済みsplit IDはnil・UUID型・編集前の文書の全エンティティとの衝突を検査し、木の深さ・数の予算は既存validateで再検証する。Applyは再生成しない。
- 置換は葉を入れ替えた後、既存ClosePaneの葉・登録・ビュー処理を共用する。移す側は閉じる側の葉の位置を引き継ぎ、空いた枝を畳んだ結果、その領域が広がることがある。対象だけを `removed` にし、保護されたアプリ／ビュー束縛に変更があれば適用前に拒否する。移す側と相手が別々の同タブ端末であることを検査する。タブは存続する。
- 境界調整のアクターはsourceの直近親が要求split IDであることを再確認し、変更値が有限で0.05〜0.95であるとき既存 `ResizeSplit` で適用する。比率が元と同じ場合は範囲外の既存値も `no_change` として扱う。既存の一般向け `ResizeSplit` の値検証は保持する。入替え・移動・置換のドメインEditはプログラム内でのみ構築できるよう `serde(skip_deserializing)` を付け、新しい操作を公開Editデコーダへ露出させない。
- 入替え・辺移動・置換は既存 `set_focus` で移す側を保存フォーカスにする。元が可視なので、拡大中に開始できる元は拡大ペイン本人。入替え・移動ではその拡大UUIDを維持する。比率調整は保存フォーカスと拡大を維持し、置換は拡大を解除する。
- Applyではbefore、intent、split IDから再計画し、予定のafter・plan digestと厳密に一致させる。新規PTYを示す `added` は全操作で空、 `removed` は置換の相手一件か空。最後にlive grantを確認し、 `apply_change_report` へ一度だけ渡す。ここからの処理はアクターが所有し、HTTP応答待ちの取消に連動して中断しない。同じbeforeでの並行要求は直列化し、先行Applyで木が変われば後続を拒否する。 `no_change` のApplyは受け付けない。TUIは各確定でApplyを一回だけ送る。成功応答は実状態をafterと照合できた場合に返す。

### 表示・停止状態と入力復帰

| 開始または復帰時の状態 | 選択と入力 |
| --- | --- |
| 可視の元が稼働 | 選択UUIDと元runを `Screen.input` に束縛し、復帰先も同じrunとする。 |
| 停止した元が拡大中、または全停止 | 拡大UUIDまたは既存の初期選択を使う。 `input:null`。非可視liveも全slotの照合に含める。 |
| 停止した元の置換で拡大解除、可視liveが混在 | 元のUUIDを明示選択として保持・描画する。 `input:null` を保持し、別の稼働paneは自動選択しない。新しい `Ctrl+B Tab` で明示的に選ぶまでナビゲーションのみを許す。その間にこの停止選択から再び配置を開く場合は同じ証明規則に従う。 |
| 停止または拡大で非表示の相手 | 安定した全slotを照合して候補に含める。停止した相手を置換しても端末は起動せず、稼働中の非表示相手を置換する場合はその元runだけを回収する。 |

- 新しい `Screen` を既存 `TabProof` と別の型にする。復帰用の `TabConnection` では `scope/layout_digest/saved_focus/visible_runs` の一致と、選択paneが描画可能な端末であること、inputとそのpaneの可視runの関係を検証する。候補接続から読み直したrunを期待値に代入しない。 `display_tab` はfocus書込みを無効にして呼ぶ。停止選択は局所UIのUUIDとして保持し、見出しと該当paneに表示する。 `require_pane_choice` を使い、 `focus_next` が稼働paneを明示選択した場合と接続scope変更で停止選択を消す。同じscope内の既存Returnは維持する。
- 取消・確実な拒否・no_changeはbefore、成功とApply不明はPrepareのafterを復帰証明とする。Apply不明を再送しない。候補を開いて上記の画面比較を行い、候補WSのlive grantで全slotと保存状態をVerifyしてから描画する。状態照会専用のWSでVerifyする経路を使う場合は、そのsocketを名前付きで応答まで保持する。成功結果のafterが事前のafterと異なる場合も不明として扱い、事前の値でのみ復帰を試みる。
- 描画開始からgateを保持する。通常ループで接続がsettled、復帰待ち終了、イベント保留なし、可視投影の現在シーケンスすべてが描画済みかつACK済みになったことを確認する。可視runが空でもタブ画面の実描画完了を要求する。その後、同じ候補WSで最終Verifyする。結果を受け取ってから接続世代、画面、局所選択、保留イベント、投影シーケンスを再確認し、終端の描画で新しい `FrameWitness` を発行する。これらの確認と描画が完了した時点でgateを外し、現行のACK／入力権限チェックを通じて通常入力を再開する。停止選択の復帰はナビゲーションを開く。
- この間に入力を再開できる共通経路（通常描画、切替完了、ACK受信、マウスによる転送）をgateで覆う。元WSから受け取るrun・構成変化は保留または失敗として扱い、候補表示へ引き継ぐ際も破棄して検査をすり抜けさせない。境界を跨ぐ貼り付けを捨て、 `pending_input` により復帰時点までの保留byteを除外する。更新後に別のscope・runへの変更が判明したときや描画・最終Verifyが崩れたときは、入力を閉じたまま対象と理由を案内し、外側TTYを復元する。

### 物理入力と制限されたscope

- 開く読み取りは `handle_normal_outer` の境界とし、同じ読み取りの残りの操作や通常入力を捨てる。選択段が変わるたび次の物理読み取りへ区切り、描画時点の保留byteを `begin_overlay` の境界に使う。置換の最終確認は `Interactive::guard_physical_close` と同じ元readの条件を配置overlayにもかける。マウスや制御応答の除去後に残った `y`、貼り付け、キーリピートを含む複合readは拒む。 `discard_input` の貼り付け状態は終端まで無効に保つ。
- 固定ペインは `Interactive::route`、明示固定タブと遠隔は `Viewer::is_boundary/handle_batch_action` で制限を判定する。該当prefixに理由を表示し、overlay・gate・管理HTTPを開始せず、同じ物理読み取りの通常byteを既存どおりルーティングする。

## ドメイン固有の考慮

実行の同一性はペインUUIDとrunで照合し、結合試験で同じPIDと実入出力も観測する。通常再起動では保存された構成・比率・ペインUUIDを照合する。保護は既存アプリ・ビューの束縛を維持するために適用する。Rustの現行形式を使い、Vue、Node拡張、Python音声はプロジェクトの現行方針に従う。別タブ・別workspaceの移動は後続の利用経路で、今回の確認は `T9.02.pane-management` の1/36を加算しない。

## エラー処理 / 異常系

- 認証・形・対象・予算・受付混雑で操作前に確定した拒否は型付きの401・400・409・429。本文上限は前段で確定する413。権限の取消はアクターの適用直前まで再検証する。明示的な拒否のときも復帰先のbeforeを照合する。
- 通信は既存 `connection.rs::OPEN_DEADLINE`（10秒）を送信と応答本文の各待機に用い、候補描画・ACKの復帰は既存 `view/tab.rs::RESTORE_TAB_TIME`（20秒）に従う。最終照合も通信期限を適用し、期限超過は入力を閉じて結果不明／安全終了へ進む。利用者が相手や比率を選ぶ時間にサーバー編集セッションの寿命は設けない。
- 504、transport切断、応答の型・status・操作不一致、回収開始後の失敗、保存・公開・結果照合の失敗は結果不明。停止要求を出したあとに返るBusyを確定拒否と扱わない。既存の `apply_change_report` の結果・effect・cleanup・公開の情報を使い、afterの確認を必須とする。Prepareまでにはレイアウト更新の副作用が無い。Applyの結果が不明でもafterのみを調べ、復帰不能時はTTYを終了する。
- 認証済み処理はHTTP callerが切れてもアクターが完了まで所有する。最終確認前はEsc/Ctrl+Cで取消できる。Applyを送ったあとに離脱しても送った更新を取り消す動作にはせず、gateを閉じたまま安全に外側TTYへ戻す。

## 受け入れ基準との対応

- AC1: 三つ以上の端末fixtureの葉UUIDと比率、相手一覧から選んだUUIDが入力。domainの全木、保存state、完成VTで二葉の交換と第三の位置・境界の保持を比較する。
- AC2: 入れ子の左右・上下と両側のsourceを持つ木、実TTYで入力した方向・Enterが入力。直近親の識別子、異軸no_change、0.05刻み・両端clamp、他比率、取消前後の保存値を照合する。
- AC3: 各方向で選んだsource・peer UUIDと辺、Prepare発行のsplit IDが入力。全四方向の子順・比率・畳み込み・重複の無さ、同じ予定IDの保存と応答不明後の照合をdomain/actor・TTYで検証する。
- AC4: 確認画面に出た相手UUIDと単独の `y`、同じUUIDのstatusから試験fixtureが取得した実PIDが入力（PIDを確認画面へ表示する仕様ではない）。対象一つの `removed`、相手PIDの終了、移す側の領域・PID・runを読み、取消では同じ両実行と木が残ることを観測する。
- AC5: Begin時に採った全pane UUID/runと、fixtureの全稼働PIDが基準。各操作のafter・PTYの入出力と比較し、開始元ペインを拡大したまま、別ペインの非表示runも開始時の値と比較する。通常再起動後は隔離保存から配置・比率・生存UUIDを比較する。
- AC6: `Ctrl+B Tab` で得た局所選択と別の保存focus、外部fixtureで変えた可視・非可視run、レイアウト、保存focus、保護されたviewが入力。Begin後の候補選択中とPrepare後の両段に競合を入れ、Apply拒否または復帰gate保持とTTY属性復元を観測する。
- AC7: actorの `pause_next_domain_save` で受付後切断、HTTP tapで適用後の応答喪失を発生させる。更新数と保存数、after、candidate ACK、final Verify、同じrunの新規receiptを観測し、Applyが一回であることを確認する。
- AC8: 引数なしと絶対state dir、実SSH・固定タブ・固定ペインの各起動が入力。前二者は配置四操作を通し、後三者は管理HTTPゼロと同一readの端末receiptを確認する。既存の分割・方向・拡大と各管理の関連試験を流す。
- AC-I1: `Ctrl+B A`、候補・方向キー、Esc/Ctrl+Cの物理読み取りが入力。完成VT上の対象ID・操作と、破棄前後の同一の木・ratio・PTYを観測する。
- AC-I2: 最終確認描画後の独立Enter／単独 `y` と、Enter・マウス・貼り付け・複合readの負側入力で、Apply開始の有無とPIDを検証する。
- AC-I3: 実TTYへ元の巡回、入口、一覧の上下、方向、確定／取消のキーを送る。64paneの元を拡大したfixtureを使い、短い画面で末尾の非表示候補にも届き、通常操作後のfresh入力が元のrunへ届くことを調べる。
- AC-I4: before/afterの証明、同じ候補runのprojectionとACK、Verifyの結果が入力。稼働・停止拡大・停止と可視liveの混在を試し、保存focusと局所選択、TTY入力権限、最後の描画で新しい閲覧／mouseの証明が出ることを確認する。
- AC-I5: `one_outer_read` とHTTP/WS tapで開くreadの残り、確認前／pre-ACK／post-ACK／取消復帰直前の保留、分割貼り付け・マウスを注入する。全対象のreceiptと管理要求を調べ、復帰に成功した後のfresh入力だけが正しい端末へ届くことを確認する。

## 検証の分担

1. **ドメイン・アクター**。木、private契約と上限、状態・grant競合、予定split ID、実PID回収、受付後の保存所有を検証する。独立タスク点検を掛ける。
2. **TUI・復帰**。decoder、overlay、元readの確認、接続状態と候補投影、ACK後最終状態と入力gate、停止選択、既存フォーカスの回帰を検証する。独立タスク点検を掛ける。
3. **実TTY・利用手順**。既存fixtureから候補の実status PID、完成VT、ACK、fresh receiptを対応付け、分割と固定scope固有の観測を使う。固定したrelease binaryで隔離state／portの新旧関連スモークを実行する。作業フォルダ外のworktreeで起動を確認し、全体点検と独立最終レビューを行う。
