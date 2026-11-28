# 通常 TUI の接続先選択と遠隔端末

## 概要と設計方針

Linux の通常起動で開く手元 A を接続の起点とする。利用者は端末の `Ctrl+B m` で一覧を開き、既存の SSH 機器 B、ワークスペース、タブ、ペインの順に選ぶ。B の購読・描画・ACK を確認してから、同じ外側 TTY を使って B の run を操作する。接続中・切断中とも同じ一覧の「手元」から A に復帰できる。

A の private Unix 接続で現行の機器一覧と scope を取得し、選択した B の WS と HTTP の両方を A の scope 経由にする。登録済みの機器管理とサーバー中継、TUI の入力・購読・画像・描画を再利用する。固定 TypeScript 版からは、機器と作業先の組で選択し、画面や保留状態を解除してから接続を切り替える方針を採る。一覧で機器を選んでからその作業先を読むため、未選択の機器には接続を開かない。

## 対象範囲

- `crates/management-client/src/loopback.rs` の WS upgrade に UUID で型付けした機器経路を追加する。既存の `open/open_via` は通常経路を使う。
- `crates/tui/src/connection.rs`・`connection/tab.rs` の Endpoint、機器一覧と scope、タブ選択・status・復旧を結線する。追加する HTTP の所有は、一覧・scope open・遠隔 status に限定する。
- `crates/tui/src/input.rs`・`interactive.rs`・`view/tab.rs`・`screen.rs` で一覧、端末の入力所有、接続名、切断からの操作を扱う。対象は通常起動が使う Linux の workspace tab Viewer。
- 結合 fixture、関連する回帰検証、`docs/tui.md` の準備・操作・対応範囲を同じ work で扱う。現行のサーバー API、SSH の準備、認証、永続形式はそのまま使う。

## 依拠する既存の事実

| 事実 | 確認箇所 |
| --- | --- |
| 引数なしと `--state-dir ABS` は private Unix の起動資格から initial tab を取得して通常 Viewer を開く。発行用 lease は起動側が保持し、scope は Unix peer UID・instance・state dir の照合を通る。 | `crates/server/src/bin/soda/launch.rs::open`、`crates/management-client/src/local_tui.rs::LocalSocket::http`、`crates/server/src/runtime/bridge/local_tui.rs::serve`（[調査 F1](research.md)） |
| private router は通常 API を含む。機器 API は A の cookie で caller を確認する。catalog は A の runtime・revision と最大 32 の機器情報を返す。open は machine と expected generation を受け、同じ caller の scope 作成をサーバーが所有する。 | `crates/server/src/runtime/http.rs::local_terminal_router`、`runtime/http/machines.rs::authenticate/list/open`、`runtime/machines/metadata.rs::catalog_snapshot`、`runtime/machines/scope.rs::Registry::open`（[調査 F2–F4](research.md)） |
| 中継は WS の path、HTTP の header から物理接続を確認し、A の cookie を B へ転送せず中継側資格を使う。B の pane status の GET は現在の allowlist にある。same-peer の物理再接続では既存 scope を再結合でき、peer 交代は旧 scope を失効させる。 | `crates/server/src/runtime/http/machines/relay.rs::admit/admit_websocket` と HTTP request 構築、`runtime/bridge/dispatch.rs::path_allowed`、`runtime/machines/scope.rs::peer_changed/resume`（[調査 F4–F5](research.md)） |
| 現在の loopback upgrade は path 固定で HTTP driver を future が所有する。TUI の既存 HTTP send は driver を spawn する。WS welcome の connection UUID は A→B の物理接続 UUID と別。タブ接続は WS の state と HTTP の pane/run/PID を照合し、最大 64 の run を購読する。 | `crates/management-client/src/loopback.rs::Loopback::upgrade`、`crates/tui/src/connection.rs::Endpoint::send/current_run`、`connection/tab.rs::Endpoint::read_tab_state/open_tab`（[調査 F6–F7](research.md)） |
| 現行 Viewer は terminal frame の TTY 書き込みに続いて ACK を行い、描画済み sequence と ACK を照合して入力を再開する。既存の同じタブへの再接続は layout と全 pane/run 対を確認する。 | `crates/tui/src/view/tab.rs::resume_input/active_target/present/can_reconnect/reconnect`、`connection/tab.rs::verify_reconnected`（[調査 F8–F9](research.md)） |
| `Ctrl+B m` は現行の prefix 分岐・overlay に割当がない。既存の画面幅処理と履歴一覧のカーソル追従が利用できる。ローカル切替は既存の input reset と画像 cleanup を持つ一方、`display_tab` は waiting/question を継承し、表示済みの focus を private route に保存できる。 | `crates/tui/src/input.rs::route_key`、`view/tab/history.rs::HistoryView::frame`、`view/tab.rs::suspend_for_switch/display_tab` と `focus_after_draw`、`connection.rs::save_tab_focus`（[調査 F10 と操作比較](research.md)） |

主担当の隔離確認では、private Unix の現行 local terminal 資格で `GET /api/v1/machines` が 200 と空の catalog（runtime/revision を含む）を返した。scope open・遠隔 WS/HTTP の実 OpenSSH 経路、同一 peer の物理再接続、通常 TTY の遠隔画像描画は受け入れ fixture で確認する。

## インターフェースと識別子

| 要素 | 持つ情報と用途 |
| --- | --- |
| A の起点 | 通常起動が取得した local Endpoint・借用した session・起動側所有の lease。A の peer UID・instance・state dir scope は現行 `LocalSocket` が検証する。Viewer は B を表示しても機器 API をこの起点で呼ぶ。 |
| 機器一覧 | `GET /api/v1/machines` の runtime UUID・revision UUID、最大 32 の一意な行。UI に必要な id・label・enabled・status・profile generation・online 時の peer と物理接続を保持する。SSH target・state dir・生のエラー文は表示・保存・ログ出力の対象から外す。 |
| 遠隔の宛先 | `POST /api/v1/machines/open` に JSON `machine_id`、`expected_generation`。応答の realm は `(A runtime, machine, profile generation, B peer instance, scope)`。別に物理 connection UUID と capabilities を持つ。UUID は正規形・非 nil、capabilities は現行の形と workspace-v1・terminal-v1 を検査する。応答を選択した一覧の組と照合し、選択確定時と復旧時も A の最新一覧の同じ行と照合する。無関係な行の revision 変化だけで選択を無効にしない。 |
| WS と HTTP | remote Endpoint に組で保持した scope・物理 connection UUID を使う。WS は `/api/v1/machine-channels/{scope}/ws/{connection}`、HTTP status は `/api/v1/machine-channels/{scope}/api/v1/panes/{pane}/status` に `soda-machine-connection-id: {connection}`。経路は型と固定 path から生成する。ソケットと Host・Origin・cookie は A 用。HTTP の送信先・WS の path を応答文字列から組み立てず、redirect も追わない。remote Endpoint で private route を呼べないよう入口を分ける。 |
| 作業の位置 | `TabScope` と明示した `Target { pane_id, run_id }`。接続先と一緒に持つ。A を離れるときに last local のタブと表示 focus・run をメモリーへ保存する。稼働 pane のない A はタブを入力不可で復元できる。B の選択や focus のための保存形式を追加しない。 |
| 入力と非同期結果の所有 | Viewer 内の選択世代、宛先、物理 binding、WS、対象 pane/run を確定時に結ぶ。WS 上の検証は既存の request ID と projection sequence を併用する。接続・選択の交換で世代を変え、旧 socket・clipboard・描画待ちの完了結果を新しい状態に適用しない。 |

新しい一覧・open・遠隔 status の HTTP は Unix 接続・HTTP driver・body 読み取りを一つの待機処理が所有する。期限や Esc で future を drop すれば、driver や body が TUI 内に残らない。A が既に受理した scope 作成には既存の所有・回収が働く。取消で scope の作成自体が取り消されたとは扱わない。

## 選択と画面

- `Ctrl+B m` で「接続先」を開き、現在の接続先とキーを見出しに表示する。最初の行は「手元」、続いて label と状態を持つ登録機器。オンラインかつ enabled の行だけが確定可能。無効・切断・取得失敗は状態を示す。A の一覧を取得できない場合も「手元」と退出操作を出す。重複 label は短い machine ID で識別する。
- 同じ一覧内の次の段で、B の state から workspace、tab、現在の layout で選択できる terminal pane を順に出す。保存 focus は初期カーソルの目安に使う。pane の段だけ、選んだ tab の最大 64 の terminal に scoped status を問い合わせ、稼働 run を候補にする。空・停止中・確認不能の行は理由を表示する。選んだ pane の Enter で B を新しい仕事先として確定する。
- 上下矢印で候補を移動し、カーソルに合わせて表示範囲を送る。横幅は文字セル単位で切り詰め、制御文字を除く。行が一つしか取れない場合も選択中の一行を表示して上下と Enter を受ける。リサイズは同じ候補を選んだまま再描画する。機器・workspace・tab・pane の段で Esc は切替全体を取り消して元の画面へ戻る。問い合わせ・購読・描画待ちの Esc も同じ取消を行う。
- 手元の行を Enter すると last local へ戻る。保存時から稼働 run が無かった場合は、同じ A とタブが存在し、今も選択可能な稼働 run が無いことを再確認して入力不可のタブを復元する。新しく稼働 run が現れた場合やタブが無くなった場合は明示的な作業先の選び直しへ進み、ペインを自動作成しない。B が切断中でも、A の private lease と保存したタブ・同じ run が有効なら復帰する。保存 run が変わった場合は新 run を自動的に選ばず、「手元の作業先が変わった」と表示する。手元の行から A の現状を読み、同じ workspace→tab→pane の段で A の稼働 run を明示的に選び直せるようにする。この後も既存のローカル操作を用いる。
- 確定に先立ち最新の catalog と scope、現在のタブ構造、選択行の pane/run を再確認する。新しい WS の welcome/state、同じ binding の scoped status から既存のタブ購読を組み立て、候補を拾った scope・tab・pane/run と照合する。遠隔タブは指定した初期 pane を表示上の focus とし、private focus 保存を予定しない。現在性の確認、フレーム全体の書き込み、同じ購読/sequence の ACK 完了を経て入力可とする。途中に候補や run が変われば候補を破棄し、元の宛先への復帰処理を行って「候補が変わったため再選択」を示す。候補取得時と異なる run を自動で採用しない。
- 通常画面の見出しは先頭に「手元」または「遠隔 {label}」を置く。待機画面は「接続中 {候補名}」、接続を失った画面は「遠隔 {label}・切断」と状態を示す。狭幅では接続先種別と名前を操作ヒントより先に残す。候補を表示している間は元の端末出力を隠し、A の projection を B 名の下に描画しない。取消は元の名前に戻してから、その宛先で現在も有効と確認できた表示だけを再描画する。

### 遠隔での操作範囲

| 操作 | 遠隔での扱い |
| --- | --- |
| キー、確定 UTF-8、ブラケット付き文字貼付け | 選択中で描画と ACK が完了した run の現行 `pane_input`・input modes・上限を使う。 |
| `Ctrl+B Tab` / 逆順、`Ctrl+B h/j/k/l` | 現在タブ内の稼働購読のうち、同じ realm で表示と ACK が確認できた pane に表示上の focus を移す。保存を伴わない。 |
| `Ctrl+B m`、`Ctrl+B q` | 一覧、退出。切断・再接続待ちでも利用できる。 |
| `Ctrl+B u`、`n/p/1…9` | 遠隔の別 workspace/tab は一覧から選択する。これらの既存ショートカットでは「Ctrl+B m で作業先を選択」を表示する。 |
| `Ctrl+B z/v/-`、`H/F/G/S/O`、質問と通知の操作 | 利用不可を表示する。private focus 保存、ズーム、分割、履歴、fork、Git、予約、通知・質問の補助接続、mutation の実行へ進まない。remote tab の waiting/question 購読を有効にせず、A の結果や待機状態を継承しない。 |
| `Ctrl+V` の画像クリップボード | 「遠隔の画像貼付けは利用できません」と表示する。画像取得の helper 起動、A 側 upload、返ったパスの入力、Ctrl+V の自動フォールバックに進まない。端末アプリによる文字貼付けはブラケット付きの入力経路を使う。 |
| 対応する画像の表示 | 既存の外側端末の能力検出と画像予算を使って `pane_subscribe` を行う。対応しない端末では文字表示を継続する。 |

遠隔の補助操作は、Action を実行する地点で宛先を判定して手前で返す。private ルートの多いローカル helper に遠隔の UUID と組み合わせて A Endpoint を渡す経路を作らない。ローカルクリップボードから得たパスも、開始した Viewer 世代と同じ A・WS・pane/run でしか利用できない。

## 状態と失効

| 状態 | 入力の所有と遷移 |
| --- | --- |
| 表示・入力可 | 端末の入力は現行 TTY と稼働 run の組が所有する。一覧の prefix を処理する時点で pane への新規入力を止める。同じ read batch 内の残りや入力キューを一覧や次の pane へ持ち越さない。 |
| 一覧・問い合わせ待ち | TTY は一覧が所有する。矢印・Enter・Esc と終了はローカル、文字や貼付けは破棄する。制御キーと外側 resize/signal を、一覧や接続の future と並行して処理する。各段は単一の処理を所有し、Esc や新しい一覧開始で旧 future を取消す。リサイズで新しい宛先を選ばない。 |
| 切替・初回描画 | 元の画面の端末画像、入力待ち、queue、projection/ACK、focus 書込み、補助画面の状態を先に取り除く。既に送信した入力の結果を確認できなければ元の宛先で「入力結果不明」と表示し、再送しない。貼付けは既存 decoder と同様に開始済みの残りを終端まで破棄する。処理中に届いた TTY 入力は解禁前の backlog として捨てる。確認済み projection があっても、ACK 前は pane 入力不可。 |
| 取消・失敗後の復帰 | 候補を drop し、開く前の宛先と選択位置を使う。一覧を開く前から切断表示だった場合は、その同じ切断状態へ戻し、取消を理由に再接続を始めない。元が入力可能な画面だった場合は、以下の復帰処理を行う。元の購読が生きていれば現行 overlay の描画・ACK の順を通して再開し、閉じていれば同じ宛先・run を検査して購読を作り直す。再検査に失敗した元の遠隔は切断表示を保つ。ローカルへ戻すのは「手元」を確定したときだけ。 |
| 遠隔切断・復旧待ち | B の socket が閉じる、run が終了する、読み取りや投影が失効する場合は pane 入力を閉じ、画像と旧 binding の仕事を解放する。接続を失った B の名と理由を表示し、一覧・終了のキーは pane が準備できていない間も有効。A の lease が失効した場合も切断表示で終了可能とし、別の資格を自動発行しない。 |
| 終了 | 外側 TTY の既存 cleanup と復元を使い、選択・再接続 future、WS、待機中のキューや画像を廃棄する。B の PTY の stop/kill は発行しない。 |

機器切替は、端末への入力可否と独立したローカル操作として処理する。通常キーボードからの Esc と `Ctrl+B q` は、接続待ちや画像描画待ちの既存 guard に選択所有の取消を加えて扱う。不完全な UTF-8、prefix、escape sequence、ブラケット付き貼付けの途中を別の宛先に渡さない。既存の stop と TTY 書き込みの完了判定を保つ。

遠隔の自動復旧は既存 `can_reconnect` 相当の待機・入出力が落ち着いた transport 切断に限る。A の最新 catalog で同じ A runtime、machine、enabled、profile generation、peer を確認し、open の結果が元の scope を含む同一 realm と一致することを確認する。物理 connection の更新は許容し、新しい binding で WS と scoped status を開く。既存 `verify_reconnected` の選択構造・全購読 pane/run と、保持した active target が一致する場合だけ、新しい projection、画像、ACK を作り直して入力を再開する。A/B の同 UUID、B の同じ peer 内の run だけの交代、別 peer・scope・世代は同一の作業とみなさない。接続先や run の交代を認める操作は一覧の明示選択のみとする。未確定操作を伴う切断は「入力結果不明」「再選択が必要」の状態に入り、自動再送・自動再開の対象から外す。

## エラー処理と上限

一覧中に元の B 自体の資格失効・realm/run不一致・結果不明などを観測した場合は、一覧開始時の状態よりその切断理由を優先する。候補を取り消しても同じ切断表示へ戻し、自動再接続しない。候補の描画のためだけに旧投影を解除した場合は、元の宛先・runが有効と確認できれば新規購読・描画で復帰できる。空の手元タブへの再取付けも、明示的な「手元」と同じ構成・稼働runゼロの確認を行い、入力不可で戻す。

- 一覧・open・作業先取得・確定前の status/WS の各待機段は操作全体で最大 10 秒。複数の HTTP status があっても一件ごとに時計を延長しない。切替候補の初回表示は既存の RESTORE_TAB_TIME と同じ 20 秒を候補全体の枠として用い、projection/ACK の個別期限も守る。自動再接続全体は既存の 12 秒を上限とし、一時的な transport/unavailable に限り間隔を空けて再試行する。候補の取得から初回描画までに資格・候補が失効する、scope/peer/run が不一致になる、または期限切れになる場合は、候補だけを破棄して元の宛先への復帰処理を行う。元の購読が失効していても、元の宛先・run の再検証と必要な再購読に成功すれば復帰する。その再検証または再購読にも失敗した場合だけ、元の宛先の名を保つ切断状態を表示する。自動復旧の処理中に資格・scope が失効する、peer/run が不一致になる、または復旧期限を超えた場合は、B の名を保つ切断状態と再選択の案内を示す。
- catalog は最大 128 KiB・32 行、open 応答は 8 KiB、status は既存の 8 KiB、state は既存の domain document 上限（4 MiB）と WS 制限で受ける。機器一覧と選択中の一つの state を保持し、タブごとの候補・購読は最大 64 terminal。問い合わせを並列に積まず、元の Viewer 購読と選択中の一つの読み取りまたは交換候補に絞る。選択中に別機器のサマリーや監視接続を開かない。利用者が一覧を読む間、候補の読み取り WS は閉じ、確定時に検査し直す。
- 旧購読を一覧中に維持する場合は、既存の overlay 上限（512 event と `16 * FRAME_BYTES`）および restore 期限を使う。上限・失効に達した旧購読は閉じ、元画面に戻るときに同じ run を確認する。一覧入力をバックグラウンド購読の失敗で失わない。切替では既存の入力予算（64 KiB）と外側画像・projection の予算を使い、新旧の画像を重ねて保持しない。閉じた scope/SSH 資源の回収は既存の scope と lease の所有境界に従う。
- 一覧で失効、無効化、利用不能を区別し、catalog conflict や確認できない open では候補を破棄し、元の宛先への復帰後に一覧の再読込みを案内する。scope binding の拒否や失われた応答は次の宛先を確定する根拠に使わない。入力応答不明、projection の部分書き込み、失効した ACK は新しい描画の成功や送信済み入力の確認として扱わない。画面には分類したエラーを出し、cookie や path、SSH の詳細や応答本文を出さない。

## 検証と作業分け

1. **機器 API と宛先の結線。** 型付き upgrade、owned HTTP、catalog/open と remote scoped status、宛先照合を既存の下層に追加する。HTTP/WS の宛先と取消、資格と realm の所有を taskcheck する。
2. **通常 TUI の画面・状態・入力。** 一覧、切断・取消・復帰、projection と画像、補助操作の境界を結線する。入口と同じ read 内のキー、復旧、画像のパス、ACK の所有を taskcheck する。
3. **固定製品での結合と利用文書。** 変更 source を固定し、主担当が既存 release target で `--release --locked` の候補を一度用意する。隔離 state/port・一時鍵の実 OpenSSH と実 PTY で A/B を構成し、候補の通常起動を使う。候補とコミットの対応、nonce、peer/物理接続/run の区別、TTY の描画と入力先、終了と後片付けを観測する。変更に関係する既存ローカル検証に絞り、コミット済み別 worktree の起動確認と独立 cross、最後の新しいコンテキストでの全差分レビューを行う。修正した差分は再レビューする。

実 SSH の結合 fixture は A/B に同じ pane UUID と各サーバーが通常生成する run を持たせ、異なる nonce と入力記録から送信先を識別する。pane/run の完全な組も同じにした機器分離は、接続層と Viewer の隔離 fixture で別に確認する。UUID生成を上書きする製品フックは追加しない。B の同じ peer/run のまま SSH link のみ交換する試行、同じ peer のまま run のみ変える試行、B を再起動して peer を変える試行を独立に置く。入力所有の負対照は、①一覧を開く read と待機中に混ぜた通常キー・UTF-8・貼付け・Esc が背後の A/B run に届かない、②A で開始した画像貼付けの遅延結果または応答不明の B 入力を、同じ UUID の他方や再接続先に反映・再送しない、の二つ。純粋な socket mock だけに頼らず、実 PTY の記録を確認する。失効、無効化、物理切断、応答喪失は隔離 fixture のみで起こす。

## 受け入れ基準との対応

- AC1: A の catalog から名前・状態・識別子、scope から B の state と status を得る。通常起動の一覧で online・disabled/切断・手元を見分け、B を選び、別の候補を Esc で取り消す。保存時から稼働 run の無い A から B へ移って戻る試行も置き、同じ空タブの入力不可表示と、新 run を自動選択・作成しないことを確認する。
- AC2: 実 SSH の B の PTY に固有 nonce の文字・小さな対応画像と入力エコーを出させる。通常 TUI の外側 TTY で B 名・描画と後続出力を観測し、通常キー・確定 UTF-8・ブラケット付き文字貼付けがその run に入ったことを B 側でも照合する。
- AC3: 実 SSH の A/B に同じ pane UUID・通常生成 run・異なる記録を用意し、接続層/Viewer fixtureでは同じ完全なTargetも使って、候補取得後、切替中、物理再接続、同 peer の run 交代、B 再起動の各入力境界を確認する。補助操作と遅延 clipboard の入力は外側 TTY から起こし、A の保存・A/B への書込み・B への A のパスや旧画像の引継ぎがないことを両側で確かめる。
- AC4: fixture の実 SSH link を切り、B 名付きの切断中に一覧から A の同じ run と nonce に戻る。別の試行で same-realm/same-run の再接続だけが新規購読・描画と ACK 後に入力可になること、peer 交代には明示選択が要ることを観測する。
- AC5: A の fixture lease 失効、機器無効化・世代更新、旧応答喪失・部分描画を個別に起こし、入力結果不明の表示・再送なし・失効 ACK の排除を確認する。退出キーまたは終了 signal の後、外側 TTY の復元と B の同じ PTY の稼働を確認する。
- AC6: 固定候補に対応する関連ローカル検証、コミット済み別 worktree の通常起動、独立最終レビューの結果を記録する。`docs/tui.md` に登録・接続の準備、一覧、復旧、未対応操作を記載する。
- AC-I1: 実外側 TTY の `Ctrl+B m` で一覧とキー案内を表示し、Esc で元の画面を戻す。
- AC-I2: TTY から矢印・Enter を送って機器と作業の段を選び、確定前と問い合わせ中に Esc を送る。元の宛先と run が保たれることを隔離 PTY で照合する。
- AC-I3: 小さい端末と表示行数を超える A の機器行・B の作業先行を fixture に用意し、矢印で画面外の候補を選び、入力後にキーボードのみで A に戻る。
- AC-I4: nonce 付きの B の最初の frame/ACK を遅らせ、外側 TTY からの入力は確認後だけ選択 run に届くことを観測する。Esc 後は元の稼働 run でのみ再開する。
- AC-I5: 一覧開始と同じ read、入力不可の待ち、物理切断の各状態へ TTY のキー・貼付けを注入する。A/B の入力記録で漏れを点検し、待機中の Esc、切断中の一覧と手元への復帰、`Ctrl+B q` を確認する。
