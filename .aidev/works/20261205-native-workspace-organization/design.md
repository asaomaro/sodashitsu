# 仕様 — ワークスペースの名前・順・手動グループ

## 概要

Linux の通常 Web、`sodactl workspace`、通常 TUI から、ワークスペースと手動グループの名前・所属・並びを整理する。既存のセッション文書に保存し、開いている端末を維持する。

## 設計方針

- 通常一覧の単位は保存済みワークスペース UUID と手動グループ UUID。グループ順は `Snapshot.groups`、所属は `Workspace.group_id`、所属内順は `Snapshot.workspaces` を所属で絞った順。末尾の「グループなし」は `null` の表示で、保存するグループ行や UUID を持たない。保存 schema version と既存 ID を維持する。
- 新規操作の入力は確定時に見えていた対象と、操作に必要な現在値で構成する。1 操作を owner が直列に照合し、単一のメタデータ変更として確定する。無関係な pane/run の変化や全体の focus を照合条件に含めない。端末への入力復帰は各画面で独立して確認する。
- 既存の CLI/TUI 改名は同じ `Edit::RenameWorkspace` として残す。Web 改名は専用入口で現在ラベル・所属を確認してから同じ edit を実行する。Git/worktree の代表項目とグラフの配置・線・操作は既存経路を使う。

## 対象範囲

- Domain の整理 edit、Linux の共有 wire 型とローカル通常入口、既存 Hub owner での確定。
- Web の sidebar・整理用 dialog と送受信、CLI の `workspace organize`、TUI の通常管理 overlay と現行の選択一覧。
- 該当操作の試験、Web・CLI・TUI の手順と範囲の記述。

## 依拠する既存の事実

- `crates/domain/src/model.rs:14,23,164`、`crates/domain/src/validate.rs:4,78`、`crates/domain/src/operations.rs:449,471,761` に current 型・参照検査と label 更新。既存の UUID 生成は `crates/domain/src/lib.rs:44`。Web の current document decoder は `web/src/protocol.ts:326`。
- `crates/server/src/runtime/panes/mod.rs:1546`、`crates/server/src/runtime/panes/hub.rs:1378,1402,3249` に通常セッションを受ける owner、現在 document、保存完了の効果と公開。公開 watch は `crates/server/src/runtime/panes/source.rs:260,299` と `crates/server/src/runtime/ws.rs:1619`。確定前に内容を変更していないことが分かる保存結果と、不明な保存結果の区別は `crates/server/src/runtime/storage.rs:147,1456` の効果を使える。
- `crates/server/src/runtime/http.rs:99,126,792,1059`、`crates/server/src/runtime/bridge/dispatch.rs:67,229` では HTTP origin とセッションの検証、通常ターミナルの専用 router、遠隔許可済み汎用 edit が分かれている。`crates/server/src/runtime/http/work.rs:115` は bridge secret を通常専用操作から排除する既存例。`crates/server/src/runtime/bridge/local_tui.rs:163,205` は同 UID の通常 TUI に専用 router と既存セッションを提供する。
- CLI の通常 HTTP と状態取得は `crates/sodactl/src/machines.rs:276,288` と `crates/sodactl/src/workspace.rs:223,441,458`。TUI の通常キー・入力復帰は `crates/tui/src/view/tab/tab_management.rs:91` と `crates/tui/src/view/tab/workspace_management.rs:132,379`。番号選択のグループ順・折り畳みは `crates/tui/src/navigation.rs:51`。
- Web の state・一覧・入力ゲートは `web/src/components/WorkspaceSession.vue:288,415,1425,2114,2136`、既存 dialog の focus 所有は同 `finishArrangement`（2046）、IME と disclosure は `web/src/components/MachineManager.vue:142,192` と `web/src/components/DisplaySurface.vue:22`。
- 固定 TS では同一 container 内で一つ前後、所属追加/解除は末尾、削除は未所属末尾へ順序を維持して移し、折り畳み時は現在行を残す。通常コンテキストメニューには workspace UUID で変更する導線がある。Git 代表を束ねる native グラフは `crates/server/src/runtime/panes/graph_worktrees.rs:446` と `crates/domain/src/graph_layout/arrangement.rs:5`。[固定 TS と標準 UI の一次照合](primary-notes.md)

## インターフェースとデータ構造

### 通常 Linux API

`POST /api/v1/workspace-organization` を通常 HTTP router と local terminal router に登録する。Web は ready になった通常接続で同じパスの認証済み `GET` が 204 のときに整理導線を出す。GET は利用可能性だけを返す。データの読み取り・結果照会は Web の current state/read、CLI の `GET /api/v1/state`、TUI の `read_selection_state` を使う。

POST は既存の origin・Host 検査、通常セッション、`application/json` を要求する。ハンドラと認証付き owner job は bridge secret を拒否し、遠隔ブリッジの許可リストへ追加しない。通常 CLI は既存の `Server::request` と cookie/TLS を再利用する。Web/TUI の接続・選択の世代はクライアントで送信と入力復帰を守る。owner は実行前にセッションを再照合し、保存を受理した後は通常の保存完了を所有する。応答前に失効した場合は結果不明として扱う。新規 domain edit は `skip_deserializing` とし、既存の公開汎用 edit JSON の受理範囲を維持する。

Rust の共有 wire 定義は `crates/protocol/src/workspace_organization.rs` に置く。Web は同じ有限の shape を検証する。各 request は JSON object、`op` は下表の snake_case、未知項目と欠落項目は拒否。UUID は正規表記の非 nil UUID。表の「nullable」値は明示の null を許す。

| op | 必須入力 | owner が照合する値 |
| --- | --- | --- |
| `rename_workspace` | `workspace_id, expected_label, expected_group_id` (nullable), `label` | 同じ workspace の名前と所属 |
| `create_group` | `group_id, label` | 提案した新規 UUIDv4 が current document のどの entity ID とも衝突しない |
| `rename_group` | `group_id, expected_label, label` | 同じグループの名前 |
| `set_membership` | `workspace_id, expected_group_id` (nullable), `destination` (nullable または `{group_id, expected_label}`) | 移す workspace の現在の所属。入れる場合は宛先 ID と表示名 |
| `delete_group` | `group_id, expected_label, expected_member_ids` | グループ名と、確認時に示したメンバーの順序付き UUID 列 |
| `set_collapsed` | `group_id, expected_collapsed, collapsed` | 同じグループの折り畳み状態 |
| `move_workspace` | `workspace_id, expected_group_id` (nullable), `direction`, `expected_neighbor_id` (nullable) | 同じ所属で、指定方向の直近の相手が一致する |
| `move_group` | `group_id, direction, expected_neighbor_id` (nullable) | グループ一覧で、指定方向の直近の相手が一致する |

`direction` は `previous` / `next`。相手がないときには expected_neighbor_id を null で表す。クライアントが確定した後に相手が増減・移動した場合は、適用時に owner で検出する。名前や run など、該当する照合欄にない変化を理由に拒否しない。

メンバー列は既存のエンティティ上限と同じ最大 8192、重複禁止。ラベルは空欄を許し、NUL を拒否し、UTF-8 最大 16 KiB。入力欄では通常の単行テキストを扱い、既存の current label は確定条件として変換せず送る。空名の表示は既存 workspace の fallback と、無名グループの見出しに短い UUID を併記する。既存 4 MiB 文書上限と共通エンティティ上限に従う。専用 POST のみ JSON 本文上限 512 KiB と既存 body-read timeout を使う。最大長の旧・新ラベルを最大 6 倍にエスケープする改名は約 192 KiB、8192 UUID（区切り込み約 312 KiB）と最大 96 KiB のエスケープ済みラベルを使う削除もこの上限に収まる。応答は 4 KiB 以下に制限し、実データは既存の状態取得の上限を使う。

成功は 200 と `{status:"ok",op:OP,result:"changed"|"unchanged",target_id:UUID}`。OP は上表の 8 種類の操作名から、依頼された `op` をそのまま返す。クライアントは `op` と `target_id` を依頼内容に照合する。作成の対象 UUID は入力で確定した UUID。作成と削除の成功では `changed` を返し、他の操作では実際の変更の有無を返す。`unchanged` は保存・状態配信を行わない。失敗の固定コードと HTTP status は後述する。

### UUID と順序の更新

- 作成の UUIDv4 は Web の `crypto.randomUUID()`、Rust クライアントの `sodashitsu_domain::new_id()` で一度生成する。Web/TUI の確認を開いた時点、CLI の実際の送信準備で ID を持ち、失敗・結果不明にも表示する。owner は v4 と current document 内の一意性を検査する。衝突は別グループへの適用に変えない。UUID は名前の重複を許す状態でも結果照会のキーになる。
- グループ作成は末尾に未折り畳みで挿入する。所属は別の確定操作で指定する。所属追加・解除では今の位置から取り出して宛先の末尾に置く。同じ所属指定は変更なしとする。グループ削除は確認したメンバーを順序のまま取り出し、所属を null にして未所属末尾に連ね、グループ一行を除く。影響外のワークスペース同士の相対順は保つ。
- 同じ入れ物内のワークスペース移動は、その所属から求めた隣接する 2 件の配列位置を交換する。グループ移動は groups の隣接 2 件を交換する。端で相手なしが確認内容と一致すれば変更なし。別の入れ物への移動は所属設定に限る。空ラベルへの変更、既に同じ設定値、端の変更なしを通常結果として扱う。
- owner は通常の `Hub::call` と認証付きキューを利用する。処理時に現在 document で前提を比較し、`State::plan_edit` で変更を作る。metadata edit では `Change.added/removed` を空、focus・active tab・pane・view・desktop binding は同じ値とする。変更があれば `State::publish` の通常保存・公開へ渡して `Publication` を分類する。トポロジの起動、停止、slot 更新を経由する必要はない。保存前の topology preflight は既存処理を使う。

## 振る舞い

### Web

通常 sidebar に「ワークスペースを整理…」を置く。表示はグループ順、各グループ内の workspace 順、未所属の順。グループ見出しの native button は `aria-expanded` を持ち、Enter/Space とクリックでそこに表示された折り畳み状態から明示的な反対値を一度送る。折り畳み内でも現在 workspace 行を残す。非現在行の非表示は sidebar の表示に限り、全 pane を解決する `items`・選択 UUID・terminal subscription は保持する。remote の通常描画と既存操作を維持する。

管理 dialog は全グループ（空グループを含む）・全 workspace を表示し、名前・完全な UUID・所属を確認できる。workspace の名前、所属選択、前後移動、グループの作成・改名・折り畳み・前後移動・削除を操作できる。選んだ行の位置を DOM の index で保持せず UUID を使う。前後の端はボタンを無効化する。名前は現在値を初期入力とし、選択や下書きの後に操作内容を見せて別の確定ボタンで送る。削除の確認ではグループ名、メンバー ID と件数、全 workspace が残りグループなしへ移ることを示す。空の現在表示でも管理とグループ作成を開ける。

native dialog の初期 focus は見出し、名前入力では入力欄、削除確認は「戻る」または「取消」。Tab/Shift+Tab で内部を移動し、Esc は確認や編集を取り消し、一覧から閉じる。フォーム送信とショートカットは composition 中に受け付けず、OK の長押し・連打は 1 件だけを送る。背景選択・入力は `managementOpen`/`inputBlocked` と `PaneView.blocked`、dialog イベントの伝播制御で止め、開く前に未送信の端末入力を破棄する。

一覧は state_changed で更新する。確認の前提が変わったときと 409 は現在状態を読み直して選び直せるようにする。送信済みの応答は現在の接続と dialog/操作世代で照合する。確定後は対象行または一覧見出しへ戻り、続けて編集できる。閉じる場合は自画面に focus の所有があるときだけ opener か使用可能な一覧の操作へ戻す。端末への通常の入力再開は、利用者が既存の pane 選択で現在の端末を選ぶ経路を使う。

### CLI

既存コマンドと `workspace list` の JSON を維持する。追加する入口は `sodactl workspace organize`。共通の `--url`、`--ca-file`、`SODA_SESSION` と完全な UUID を使う。`list` は現在の groups（名前、折り畳み、並び）、workspaces（名前、所属、並び）を表示し、`--group UUID` を与えればその行とメンバーを読み取れる。

| organize のコマンド | 操作者が指定する入力 |
| --- | --- |
| `group-create` | `--label LABEL` |
| `group-rename` | `--group UUID --label LABEL` |
| `set-membership` | `--workspace UUID --expect-group UUID\|none --group UUID\|none` |
| `move-workspace` | `--workspace UUID --expect-group UUID\|none --direction previous\|next` |
| `move-group` | `--group UUID --direction previous\|next` |
| `collapse-group` / `expand-group` | `--group UUID` |
| `group-delete` | `--group UUID` だけなら読取りで、名前、順序付きメンバー ID、保持の影響を返す。送信には `--confirm UUID --expect-label LABEL --expect-members UUID[,UUID...]\|none` が追加で必要 |

変更コマンドは明示呼出しが確定。送信前に同じセッションで一覧を取り、該当 UUID の現在値と隣接相手を wire にする。所属を指定したコマンドでは操作者の `--expect-group` と読み取った状態が違えば送らない。削除はプレビューの確認値を使い、一致しなければ現況を表示して再確認を求める。成功には対象、変更あり/なし、失敗には送信前・拒否・不明の区別と識別可能な対象を現行 CLI の JSON/終了コード規則で返す。結果不明は `list` による確認を案内し、書込みの自動再試行をしない。

### TUI

通常ローカル TUI の `Ctrl+B`、大文字 `U` で整理 overlay を開く。`Ctrl+B u` のクイック選択、既存の `Ctrl+B W` 改名、作成・終了を維持する。既存の通常 tab-management の eligibility を使い、遠隔・固定表示・グラフの端末窓では開かない。

overlay 一覧は全グループと workspace を列挙し、現在 workspace の行を初期選択にする。上下、PageUp/PageDown で行移動、Enter で行の操作選択、`n` でグループ作成、`r` で現在状態の読取り、Esc で戻る。行の操作選択には、group の改名・折り畳み・移動・削除と workspace の所属・移動を出す。workspace 改名は既存ショートカットを案内する。所属の候補はそれぞれの UUID と名前、末尾の「グループなし」。名前入力は既存の UTF-8 Draft 編集、変更・削除は確認表示を出し、別入力の単独 `y` で確定する。Enter や貼り付けは確定に使わない。Esc・Ctrl+C で取消し、確認から戻ったときは可能なら元の行に戻す。端での並べ替えは選択不可。確認画面に対象の完全 UUID と影響を表示し、画面に収まらなければページ送りし、影響表示まで到達できない端末サイズでは確定を受け付けない。

通常 overlay 中は `suspend_for_switch` と既存の入力分類を使い、キー、貼り付け、mouse/wheel は PTY に送らない。待機中の shell 出力で管理行や選択を切り替えない。一覧再読、送信前の照合、確定後の現在状態取得は通常 local terminal router 経由。背景の log/output に起因する run のサンプルは metadata 確定の条件にしない。閉じるときは既存の `restore_proof` と同じ接続・選択の検査で、同じ run の描画が済んでから入力を開ける。安全に表示できない場合は現在の UUID と理由を通知し、別の端末に自動で入力を再開しない。

## ドメイン固有の考慮

- 確定の比較対象は必要なメタデータに限定する。一つの owner が比較と保存開始を順番に行い、利用者が確認した操作を別の UUID に付け替えない。確定待ちの shell 出力、pane run の個別終了、別クライアントの他グループ改名だけでは、関係のないメタデータ編集は拒否されない。
- UUID と端末構成は保存・再起動で維持する。再起動後の端末は既存の復元契約に従い、実行中の run を維持する検証は再起動前の同一プロセスに対して行う。グラフの既定表示が workspace の配列順を読むことは、正常な順変更の波及として扱う。
- 今回の作業単位は、共有の確定・wire、通常 Web/CLI/TUI の入口、正式検証と利用手順の三つ。重要な状態・保存・所有と入力復帰は限定試験または独立点検を充て、利用経路の結合はコミット済み別 worktree の正式 smoke で確認する。

## エラー処理と結果照会

owner が確定した拒否は `{status:"rejected",code:CODE}`。通常 HTTP の入口で拒否された場合は既存の HTTP エラー shape を使う。型付き応答の status と HTTP status を照合し、汎用の 5xx や不正な成功応答は結果不明とする。

| 結果 | 発生条件と扱い |
| --- | --- |
| `{status:"rejected",code:"invalid_input"}` / 400 | JSON、UUID、対象範囲、本文以外の値などが無効。クライアントで送信前にも検査し、入力を編集できる状態に戻す。 |
| `unauthorized` / 401、origin 拒否 / 403 | 通常セッションがない、失効した、または呼出し経路が対象外。確定前・owner 実行前なら処理を拒否。 |
| `target_changed` / 409 | 対象がなくなった、作成 UUID が衝突した、表示済み前提が異なる。一覧を更新し、明示的に選び直す。 |
| `busy` / 429、本文上限 / 413 | owner の未受付または入力の上限。新しい確認から明示的に操作できる。 |
| `save_failed` / 503 | 受理後の保存結果が取得でき、保存先が置き換わっていないことが確定している（`Publication` の effect None、未公開、cleanup 不明なし）。一般 HTTP の 503 と区別するため、既存 `sanitize` 方式で固定コードを保持する。 |
| `{status:"outcome_unknown"}` / 503 | 置換効果や公開結果が不明、置換後に完了報告が失敗、承認後の接続・認証の喪失、応答 timeout や無効応答。送信後の例外を未送信と扱わない。 |

Web/TUI は送信中の一件を予約し、取消や閉鎖が既に受理した保存を止めるとは表示しない。結果不明の記録を現在画面の接続世代と区別して保持し、閉じて開き直したときも同じ送信を起こさない。新しい接続での明示的な「現在の状態を確認」/ TUI `r` は読み取り専用。既存 state を読み、作成は記録済み UUID の有無と名前、削除は現行 UUID の有無や分かる範囲の元メンバー、名前・所属・折り畳み・順変更は記録した対象の現在値を照合する。期待値と一致しても「現在の状態」であり元要求の受理や履歴までは確定しない。不一致や不在も元要求の未適用の証明にはしない。古い要求は再送せず、新規操作は明示的な現在状態の確認から開始する。CLI は不明時の JSON に対象 UUID を残し、同じ照会が行えるようにする。

## 受け入れ基準との対応

- AC1: Web の sidebar 管理から選んだ workspace UUID、現在 state の label/所属、UTF-8 の入力を専用 POST に渡し、既存 rename edit に当てる。既存 CLI/TUI の改名値と、同一 workspace/pane/run の入力を確認する。
- AC2: Web/TUI の状態一覧と CLI `organize list` から得た UUID、名前入力、所属・削除確認を owner に渡す。メンバー UUID と順を確定時に照合し、他の構成や稼働中の run に影響しない。
- AC3: 各一覧のフィルター結果または groups 配列を入力にし、方向と確認済みの隣行 UUID から同じ入れ物内の二行を交換する。端と関係する変更の拒否をそれぞれ確認する。
- AC4: 現在 state の group.collapsed、利用者が選んだ UUID と現行 run/view から一覧を組む。別行が非表示になっても現在行と入力先が維持される。背景 PTY 出力と他クライアントの開閉を検証の入力にする。
- AC5: 共有保存に入れた current document を通常のサーバー再起動後に読み、UUID・名前・所属・順・折り畳みを確認する。別クライアントの state_changed、失効や遅延・不明な応答、現況読取りを使い、同一送信が重複しないことを確認する。
- AC6: 通常 Web/CLI/TUI の既存入口、既存 Git/worktree/graph の状態を検証の入力にする。追加経路と対象外を利用手順に記録し、変更に関係する範囲を確認する。
- AC-I1: 通常 Web の整理ボタンと通常 TUI の管理キーを入力にし、状態取得済みの名前・UUID・所属を確認後に送信なしで閉じられる。
- AC-I2: 状態一覧と編集値から作った確認内容を別の確定入力と結び付ける。削除影響の表示、確定前の取消、確定連打、応答喪失を確認する。
- AC-I3: Web の Tab/Shift+Tab・Enter/Space・Esc と IME イベント、TUI のキーと UTF-8 の貼り付けを入力にし、確定または取消を経て一覧・端末へ戻る。
- AC-I4: Web は opener と現在の接続・操作・focus 世代に従い一覧へ戻る。TUI は元の選択・run と current state・再描画を照合して戻る。遅延応答・再選択・run 交代時の入力復帰を検証する。
- AC-I5: dialog/overlay 中のキー、貼り付け、wheel、pointer を入力にし、背後の同一プロセスの記録で漏れがないことを確認する。閉鎖を経て照合済みの端末だけで通常入力を再開する。
