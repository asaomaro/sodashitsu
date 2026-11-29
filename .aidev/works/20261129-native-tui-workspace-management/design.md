# 仕様 · 通常 TUI のワークスペース管理

## 概要

Linux ローカルの通常 `soda` と `soda --state-dir ABS` から、独立したワークスペースの作成・表示中ワークスペースの改名・全配下の端末を含む終了を行う。操作画面は actor から取得した対象と影響を示し、確定時に actor が表示と全配下の状態を再照合する。完了後は現在の構成を読み、対象の描画と ACK が済んでから端末入力を再開する。

## 設計方針

- 既存の domain `Change` と actor の topology 適用を使う。ワークスペースと初期タブ・ペインの作成、保存名の更新、全配下の回収を既存の状態保存と PTY 所有に結び付ける。[調査 F4〜F8](research.md#事実)
- ローカル専用の管理経路で確認情報を読み取る。表示中の `TabFocus` 証明に加え、対象ワークスペース全体とグローバルフォーカスを確定に結び付ける。保存 domain の読み取り結果には背景ペインの run が含まれないため、actor の同じ処理単位でそれらを捕捉する。[調査 F9〜F10](research.md#事実)
- TS のキー割り当てと現在名から始める編集を採り、Rust のタブ管理と同じ入力所有、単独の確認キー、表示と ACK、復帰証明を使う。[調査 F1〜F3、F11](research.md#事実)

## 対象範囲

| 作業 | 実装候補と責務 |
| --- | --- |
| T1 · actor で確認と更新を成立させる | `crates/domain/src/{operations.rs,model.rs,validate.rs}` の編集・検証、`crates/protocol/src/local_tui.rs` の厳密な型、`crates/server/src/runtime/{http.rs,http/,panes/{mod,hub,topology,tab_management}.rs}` と専用管理モジュール、private bridge の試験。 |
| T2 · 通常 TUI で確認から作業復帰まで通す | `crates/tui/src/{input.rs,interactive.rs,connection/tab.rs,view/tab.rs,view/tab/}` とワークスペース管理用の接続・表示処理。 |
| T3 · 通常入口で検証して手順を届ける | 隔離した実 TTY・実 PTY fixture、既存の navigation fixture、`docs/tui.md`。正式受入時に親作業と既存進捗台帳の通常 TUI workspace-management を同期する。 |

## 依拠する既存の事実

一次ソースの固定コミットと照合済みファイルの SHA は調査の証跡にある。[調査](research.md) [ソース証跡](evidence/research-sources.json)

| 根拠 | 既存の契約・確認箇所 |
| --- | --- |
| F1〜F3 | 固定 TS `packages/client-core/src/keys/bindings.ts:111`、`packages/tui/src/actions/TuiDispatcher.ts::{newWorkspace,createWorkspace,closeWorkspaceById,renameWorkspaceById,confirmRenameWorkspace}` に対応キー、作成後の入力保留、UUID による確認先指定と改名欄の初期値がある。 |
| F4〜F5 | Rust `crates/domain/src/model.rs::Workspace::single` が新規 UUID の構成と空の既定名を作る。`validate.rs::{snapshot,text}` が保存値を検査し、`operations.rs::{Edit,Change,SessionDocument::plan}` が topology に渡す純粋な編集結果を作る。 |
| F6〜F8 | Rust `crates/server/src/runtime/panes/hub.rs::{plan_workspace,create_workspace,execute}` が従来の作成・終了を処理する。`panes/topology.rs::{plan_edit,apply_change_report,apply_change_inner,rollback_change}` が保護、起動、全 removed の停止、保存と公開を扱う。公開前の失敗にも停止の副作用があり得る。 |
| F9〜F10 | Rust `panes/tab_management.rs::prepare_tab_management`、`http/tab_management.rs`、`crates/protocol/src/local_tui.rs` に private grant、表示 proof と厳密な wire 契約がある。`crates/tui/src/connection/tab.rs::{read_tab_state,tab_management_context}` が読む保存 domain に背景 run の状態は含まれない。 |
| F11〜F12 | Rust `crates/tui/src/view/tab/tab_management.rs` と `connection/tab.rs::{verify_management_focus,verify_managed_child}` に更新一回、照合、再描画、ACK 後の入力再開がある。`scripts/smoke_terminal_tab_management.py` と workspace-navigation fixture に通常入口、完成 VT、実 PTY、切断、再起動、実 SSH を観測する材料がある。 |

## インターフェースとデータ構造

private Linux local listener に `POST /api/v1/terminal/manage-workspace` を登録する。既存の session、Origin、`soda-connection-id`、`Content-Type: application/json` を使う。要求の外形は `{"focus":TabFocus,"action":Action}`、成功は HTTP 200 の `{"status":"ok","result":Result}` とする。UUID、digest、選択 run、結果 focus は既存の型・表現を使える範囲で再利用する。

| 操作 | `action` | 成功時の `result` |
| --- | --- | --- |
| 確認情報を読む | `{"op":"inspect"}` | `{"op":"context","label":String,"cwd":Path|null,"shell":String|null,"tab_count":Int,"pane_count":Int,"last_workspace":Bool,"digest":Digest}` |
| 作成 | `{"op":"add","digest":Digest}` | `{"op":"added","workspace_id":Uuid,"tab_id":Uuid,"layout_digest":Digest,"selected":{"pane_id":Uuid,"run_id":Uuid}}` |
| 改名 | `{"op":"rename","digest":Digest,"label":String}` | `{"op":"renamed"}` |
| 終了 | `{"op":"close","digest":Digest}` | `{"op":"closed","was_focused":Bool,"focus":Focus|null}` |

`Focus` は公開済みの workspace/tab/pane UUID。終了結果の `focus` と確認情報の `cwd`・`shell` はキーが必須で、値は null を許す。正当な表示証明を持つ対象に端末起動設定がない場合は `cwd`・`shell` は両方 null とし、TUI は改名と終了の確認情報を引き続き利用できる。不正な表示証明や保存構成の検証失敗は拒否する。対象 UUID は要求の `TabFocus` で確定する。確認情報の `tab_count` と `pane_count` は actor が対象ワークスペース全体から数え、非表示・停止・アプリのペインも含める。

private の受信本文とクライアントの送信本文はタブ管理と同じ 128 KiB を上限とする。16 KiB の名前の JSON エスケープと既存の管理用 run 証明が収まる。未知の項目、欠落、未知の操作、無効な ID・digest、成功の HTTP status と `result.op` の不一致を拒否する。空 variant も厳密に解釈する。grant・表示証明・結果分類の共通化は既存タブ管理の同一条件に絞る。`manage-tab`、Focus、Zoom、Split の wire 契約は現行の形を維持する。[調査 F9](research.md#事実)

## actor の確認と更新

`inspect` と更新は actor が次を順番に行う。

1. 既存 private grant と操作の `TabFocus` を厳密に照合する。workspace/tab、レイアウト digest、可視 run 集合、選択ペインが対象。待機通知の証明は拒否する。停止タブの空 run 集合は可視 run が実際に空で、選択ペインが zoom または保存した focus と一致する場合に許す。グローバルフォーカスが None でも、これらを満たせば表示元として認める。
2. 同じ actor 状態から digest と表示用の確認情報を組み立てる。digest の入力は対象 workspace の UUID・全保存メタデータと、保存上のタブ順、全タブとペインの UUID、レイアウト、各ノードの保存内容、全ペインに対応する slot の run UUID と稼働状態、グローバルフォーカス（明示的な None を含む）、全 workspace 数。slot 不在は明示値とする。run の一覧はペイン UUID で順序を定め、保存順に意味がある項目はその順を保持する。固定フィールドの型付き構造を決定的に符号化し、管理 context 用の領域を分けた digest にする。ワークスペース数は最後の一件かどうかの表示と結び付き、グローバルフォーカスの変更は対象外への切替も検知する。通常の端末出力によって digest は変わらない。digest は確認中の一時値として保持し、永続化せず、grant と表示証明は各要求で照合する。
3. `inspect` は読み取り後にも grant を検査し、確認情報を返す。状態保存・フォーカス書込み・起動・停止は発行しない。読み取りをやり直せる。確定操作はクライアントから受けた digest を同じ手順で再計算した値と照合する。背景タブで同じペイン UUID の run が交代した場合も `target_changed` となる。照合から編集計画、適用への進入までを同じ actor メッセージで処理する。適用直前と応答直前にも grant を検査する。

domain の `Edit` に `AddWorkspace`、`RenameWorkspace`、`CloseWorkspace` を追加する。

- 作成は表示中の選択ペインの保存 shell と、元 workspace の `project_dir` があればそのパス、そうでなければ選択ペインの保存 cwd を使う。actor が確認と確定の両方で同じ計算を行う。現在のシェルプロセスから cwd を問い合わせる処理は行わない。`Workspace::single` の既定の空ラベル、project/group の初期値と、新規 workspace/tab/pane UUID を使い、新規ペインを focus にする。既存 topology により初期 run を起動し、公開済みの子の UUID、レイアウト digest、選択 pane/run を同じ actor から返す。
- 改名は対象 workspace の label を domain の既存検証で更新する。UTF-8 で最大 16 KiB、NUL 禁止、空欄を許容し、前後の空白を保持する。空欄の画面表示には既存の UUID 表記を使う。
- 終了は全タブ・全ペインを持つ対象 workspace を削除し、全配下のペインを `Change.removed` に含める。編集計画は再照合済みの完全集合を対象 ID の配下と突き合わせる。app 所有の保護に違反する終了差分は適用前に target_changed / HTTP 409 で拒否する。作成と label だけの改名は既存の app の所有範囲を変えず、同じ計画検査を通す。終了前に対象を指していたグローバルフォーカスは削除に伴い None とし、他の対象を指していた場合は保持する。その事実を `was_focused` と公開後の `focus` に反映する。

新操作用の編集計画と適用には既存の `Change`、`plan_edit`、`apply_change_report` を使う。従来の汎用 Create/Remove と fork の呼び出しは従来の入口を使う。保存フォーマットの拡張は不要。[調査 F4〜F8](research.md#事実)

## 操作画面と入力

| キー | 操作画面 |
| --- | --- |
| `Ctrl+B Shift+N` | 現在の対象と作成先の cwd・shell、空の既定名を表示する。Enter で作成。保存した起動設定がなければ作成できない理由を表示する。 |
| `Ctrl+B Shift+W` | 現在名を初期値とする改名欄を表示する。UTF-8 の文字境界で編集し、Enter で確定。 |
| `Ctrl+B Shift+D` | 対象名と短い UUID、全配下のタブ数・端末数、最後のときは TUI が終了することを示す。単独のキー `y` で確定し、`n` で取消。Enter、貼り付け、マウスでの確定は受け付けない。 |

すべての操作画面を Escape または Ctrl+C で取り消せる。改名は既存 draft の編集キーと表示フィルターを使用し、貼り付けは既存の一回 8 KiB 上限、名前全体は 16 KiB 上限で扱う。不正 UTF-8、NUL、上限超過の貼り付けは単位ごと破棄する。名前や作成条件を描画するときは既存の制御文字除去とセル幅処理を使う。確定前の取消と検証エラーから構成更新は生じない。[調査 F1〜F4、F11](research.md#事実)

操作開始時に保留入力を落とし、TUI が入力を所有した状態で `inspect` を実行する。確認情報は開いた操作と接続世代に結び付ける。inspect の読取り中と確定前の確認画面では、対象・接続世代・表示証明が変わった場合に操作を閉じ、遅れて届いた確認情報を採用しない。更新の送信開始で submitted 状態へ移り、操作前の構成/focus の変化だけを理由に更新応答を捨てない。自分の更新による state_changed が先着した場合も、結果の分類と最新 snapshot/接続への照合まで進める。submitted 中に機器や接続世代が切り替わった場合は遅い応答で表示を変えず、結果不明として案内する。受付済みの処理自体は actor が完了させる。確定時に表示した digest を使い、裏で確認情報を更新してそのまま確定することはない。取り消した後は、開き直した画面にその時点の確認情報を表示する。

開始・確定・取消を同じ read batch の境界として扱う。境界以降のキー・貼り付け・マウスは破棄し、確認待ち・更新待ち・切替中は通常の PTY 入力と画像貼り付けを停止する。確定した更新は一回だけ送る。送信後の操作は更新待ちを表示し、入力で取り消した扱いにしない。固定タブと遠隔接続では操作キーに未対応の案内を出し、inspect と更新の両方を送らない。この場合は操作画面を開かず、同じ read batch に残る通常入力も既存どおり処理する。既存の workspace 選択 `Ctrl+B u`、タブ移動・管理、分割の入口を維持する。[調査 F1、F11〜F12](research.md#事実)

## 完了後の描画と復帰

workspace の名前を既存表示接続のメタデータとして初期 snapshot と更新通知から保持する。label 単独の更新でも見出し・選択表示を再描画できる通知を出す。label はレイアウト proof・run 照合から除外し、管理 context の digest には含める。

| 結果 | 最新状態を読んだ後の振る舞い |
| --- | --- |
| 作成成功 | 最新 snapshot と表示用の接続で、成功応答の子 workspace/tab と選択 pane/run、レイアウト、現在の focus が一致することを確認して表示する。作成前の `TabRestore` はこの子 workspace に所有させる。子内の通常作業や改名で保持し、明示的な移動で別 workspace・機器・固定対象に切り替えた時点で破棄する。作成に伴う連続操作で別の子を実際に表示した場合は、その子の直接の作成元を復帰候補とする。 |
| 改名成功 | メタデータ通知または最新 snapshot で名前を更新し、表示先と元の run の再照合後に同じ端末へ戻す。停止タブは切替操作ができる状態に戻す。 |
| 終了成功 | 最新 snapshot で対象の消失を確認する。子 workspace に一致する復帰情報があり、応答の `was_focused` が真で、最新 snapshot の focus が応答の `focus` と一致する場合に、元 workspace/tab/pane とレイアウトおよび同一 run を照合して戻る。後続の表示接続でも比較を保ち、復帰するための追加の focus 保存を送らない。元の停止タブは同じ停止状態を証明できれば閲覧・移動用に表示する。 |
| 復帰候補なし・別クライアント選択 | 応答と一致する最新 focus の表示接続を安全に確立できる場合だけ、その対象を描画する。元の復帰候補を証明できない場合（pane 消失、run 交代、layout 不一致、元 workspace/tab の消失を含む）や focus が応答と一致しない場合は、別の run を自動表示して入力を解禁せず、現在の workspace/tab の UUID を示して TUI を安全に終了する。focus が None で復帰候補もない場合も同じく終了し、既存の選択画面が自動的に存在すると仮定しない。別クライアントの focus への追加保存は送らない。利用者が改めて通常起動/選択を明示したときは、既存の照合と描画・ACK を通る。 |
| 残存ゼロ | 最新の snapshot で空を確認したら、外側端末を復元し、最後の workspace が閉じられたことを示して TUI を終了する。この経路から通常起動の初期構成作成を呼び出さない。 |

復帰先が live の場合は、構成・run と最新 focus の照合、描画、対象 run の ACK、TTY 保留入力の処理が揃ってから通常入力に戻す。更新成功後に安全な表示先を確立できなければ、更新の成功と表示の失敗を別々に示す。作成直後または終了直後の focus は結果と照合するために使い、遅い応答だけを理由に現在の別クライアントの選択を上書きしない。[調査 F10〜F11](research.md#事実)

## エラー処理と操作の所有

| 段階 | 結果と TUI の扱い |
| --- | --- |
| 適用前 | 型付きの `{"status":"rejected","code":Code}` を使う。`invalid_input` は 400、grant の `unauthorized` は 401、構成・証明・focus が変わった `target_changed` は 409、受付前の `busy` は 429。共通 middleware の認証・Origin、本文上限、本文受信 timeout も既存のタブ管理と同じ扱いとする。 |
| 起動拒否 | Add の `SpawnFailed` で既存の rollback 完了から副作用が残らないと確定した場合だけ、型付き `spawn_failed` を 503 で返す。現在の作成条件では起動できなかったことを案内し、元の表示を再照合する。 |
| 適用進入後 | 上記の起動拒否の条件を満たさない失敗は `{"status":"outcome_unknown"}` の 503。停止後の Busy、保存・公開境界での失敗、適用後 grant 失効、応答構築失敗も含める。既存 topology の fault と回収の扱いを維持する。 |
| 応答の欠落・不整合 | 更新の timeout、切断、検証できない応答は結果不明と案内し、構成を読み直す。確定した拒否と結果不明を別に表示する。 |

actor に受付済みの更新は HTTP 応答の受け手が取消・切断しても処理を続ける。結果不明時は更新を自動再送せず、現在の構成を読み取る。一時的に再取得できなければ、次の明示的な確認で読み取りをやり直せる。何が起きたか確定できなくても、操作前の workspace/tab/pane とレイアウト・同一 run を最新状態で証明できれば、その端末で作業を続けられる。対象が消えているか run が異なる場合は、現在の選択を提示し、確認前の入力は破棄する。確認情報の読取り自体が失敗した場合は確認できなかった旨を案内し、更新を送らない。[調査 F8〜F11](research.md#事実)

## ドメイン固有の考慮と工程境界

- UUID は domain が発行し、既存の保存値での UUID や名称は同じ保存経路で復元する。アプリ所有、PTY 回収、受付済み操作の所有は actor に置く。実サービス・実 state・実資格情報は検証に使わない。固定 TS は参照読取りだけに使い、変更・起動しない。Linux の隔離 state と専用 port、既存 release target を使う。
- T1 と T2 は状態・所有・通信・入力境界を変えるため、タスクごとの独立点検を掛ける。T3 は cross と独立最終レビューで点検する。
- architecture を短く挟む。既存の一画面分の証明に、actor が生成するワークスペース全体の確認情報と、TUI が確認操作で消費する契約が加わる。actor が同じ処理単位で照合・確定する境界、domain が保存構成の差分だけを計画する境界、TUI が入力復帰を許す境界を、実装タスクへ分ける前に確定する。

## 検証

通常の両入口は隔離した外側 TTY で起動する。完成画面と管理 snapshot、ACK、実 PTY の一意な応答で、作成、UTF-8 改名、複数タブ・複数ペインを持つ子 workspace の終了、元の同一 run への復帰を通す。閉じる対象の全子 PID の回収と、対象外 PID・run の生存を確認する。別シナリオで通常再起動後の保存値と、最後の一件の終了後に構成・実行が再生成されないことを確認する。背景 run の再起動、配下の同数差替え、フォーカス変更と grant 失効は actor の決定論的な試験と組み合わせる。隔離 fixture の accepted 後切断と適用済み応答の喪失では、保存と実プロセスを照合し、要求が一回であることを確認する。[調査 F12](research.md#事実)

負対照は、ワークスペース固有の重要条件を外した候補で対象 assertion が失敗することを確かめる。候補には、背景 run の再照合、None を含む global focus の再照合、厳密な応答型、適用後の結果不明分類、最新 snapshot と復帰 run の照合、workspace 名だけの再描画通知、確定・取消バッチの入力遮断がある。既存の合格済み検証を再利用し、新しい負対照が必要な条件を選ぶ。正例バイナリと差分を固定し、失敗の assertion・終了コード、差分復元後の正例を記録する。固定タブと実 SSH では案内、管理要求ゼロ、通常入力の応答を確認する。

## 受け入れ基準との対応

- AC1: 隔離 fixture が両通常入口を起動し、外側 TTY から作成キーと Enter、新しい端末への一意なコマンドを送る。管理 snapshot の新 workspace/tab/pane UUID と実 PTY 応答を照合し、作成前に採った元 PID/run の生存を確認する。
- AC2: 外側 TTY の UTF-8 キー入力と貼り付けから改名を確定する。完成画面と管理通知を読み、別シナリオで同じ隔離 state を通常起動し直し、管理 snapshot の workspace UUID と保存 label を照合する。
- AC3: fixture が子 workspace に複数タブ・複数ペインを作り、全子の PID/run と元の pane/run を採る。TTY の終了キーと単独 `y` に続き、対象の消失・子 PID 回収・元の fresh 入力応答を確認する。別の一件だけの fixture で終了後の空状態と正常な TUI 終了を観測する。
- AC4: TTY の取消と不正な draft・paste、別の fixture 管理接続によるタブ/ペイン集合の変更、背景 run の交代、global focus の None からの変化を入力にする。確認時 digest が古い要求の拒否、対象の生存、誤入力・誤更新の欠如を観測する。
- AC5: 隔離 state の起動不能な shell、actor の適用前・適用後の grant 失効、fixture で受付後のクライアント切断と適用済み応答の遮断を起こす。応答・案内・要求数、保存状態と実プロセスを確認する。結果不明後は新しい読み取りと照合済みの入力復帰を観測する。
- AC6: 既存 fixture の workspace/タブ移動・タブ編集・分割キーと、固定タブ・隔離実 SSH の新キーを入力にする。新経路の送信数ゼロ、案内、続く通常入力の応答を確認する。
- AC-I1: 外側 TTY で三操作を開く。actor の inspect が返す label・保存 cwd/shell・配下数と、要求の TabFocus で固定した表示先 UUID を完成画面と照合し、取消後の再表示で未確定の変更が破棄されたことを確認する。
- AC-I2: 外側 TTY に改名の Enter と終了確認の Enter、貼り付け `y`、取消、単独の `y` を送る。終了確認画面の名前/UUIDと全配下数を fixture の管理 snapshot と照合し、確定操作のときだけ一回更新が届くことを確認する。
- AC-I3: 外側 TTY のキーだけで作成・改名・子の端末入力・確認付き終了・元への復帰を進め、子と元の両 PTY から一意な応答を得る。
- AC-I4: 外側 TTY の操作中キーと復帰後の fresh キーを入力とし、管理接続の snapshot、描画と ACK を観測する。ACK 前は両方の PTY に漏れず、完了または取消後に照合済みの端末だけが fresh キーを受ける。
- AC-I5: 境界キーと後続キー・貼り付け・マウスを同じ読取りに入れる試験と、外側 TTY から送る実 PTY の漏れ検査を組み合わせる。操作中の保留入力が破棄され、再開後に別途届いた通常入力だけが機能することを確認する。
