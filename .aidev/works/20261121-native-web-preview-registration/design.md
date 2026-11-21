# 仕様 · 開発Webアプリのプレビュー候補

## 概要と対象

実行先の現在ペインの所有者に候補を登録する。通常ログイン、選択機器の通常WS、ペイン内の配布CLIで同じ候補を読んで変更する。候補だけを登録し、後続の表示許可と転送が選べるID・世代を返す。実アプリへの接続は表示工程の操作が行う。

## 依拠する既存の事実

- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/preview/PreviewService.ts:28–51`、 `packages/protocol/src/preview.ts:27,51`、 `packages/server/src/preview/PreviewService.test.ts:16–23` が名前、port、上限、世代と状態の入力および試験を示す。
- 同版 `packages/server/src/composeServer.ts:588–604` は実際のlisten portと既存session rootの管理portを拒む。同版 `packages/cli/src/commands/preview.ts:25–58` はペインの資格を使う外部CLIを提供する。
- Rust版 `crates/server/src/runtime/mod.rs` は `listener.local_addr()` を取得してからHubを開始する。 `runtime/panes/hub.rs::Slot/invocation_slot` がペインソケットの資格と現在runを照合する。 `runtime/pane_invocation/display.rs::serve` は固定の操作と上限付き要求・応答を扱う例。
- `runtime/bridge/dispatch.rs::path_allowed` は現在の機器のTerminalClientが使う `/api/v1/ws` を許可する。 `runtime/ws/conversation.rs::deliver` と `runtime/panes/work_binding.rs::BindingScope::publish_run` は応答の接続とrunの再照合を扱う。 `scripts/smoke_agent_conversation.py::open_scope` が実SSHで機器を選ぶ。

## データとインターフェース

- 候補は `id,generation,workspace_id,pane_id,run_id,name,port,state`。最初の `id` と各変更の `generation` はRust版で発番するUUID。 `state` は `registered` または `stopped`。名前は前後の空白を除いた1〜80 UTF-16単位。これ以上の変換を掛けず、大文字小文字まですべて一致する場合に同名とする。portは1〜65535の整数。
- 通常ログインと機器選択は、現行WSメソッド `preview_register`、 `preview_list`、 `preview_stop`、 `preview_remove` を使い `workspace_id,pane_id,run_id` を明示する。登録は `name,port,replace?`、停止・削除は `id,expected_generation`。登録・停止の成功時は `{"app":候補}`、削除の成功時は `{"id":候補ID,"removed":true}`、一覧はこのペインの `{"apps":[候補...]}` を返す。値は型付きにし、任意のURL・ホスト・コマンドまたは入力項目の混在を拒否する。
- ペイン内CLIは `sodactl preview register --name NAME --port PORT [--replace]`、 `preview list`、 `preview stop ID`、 `preview remove ID`。標準のペイン資格の対象だけを使う。停止・削除でCLIはまず一覧でIDと現在世代を対応させ、操作要求はその組を送る。並行して置換されれば変更扱いで失敗し、表示した内容を元に利用者が再試行できる。ペインソケットの要求は現在の入力上限内、一覧の応答は最大8件を収める明示上限を用意する。

## 動作と所有

- `panes::Hub` が稼働中の各 `Slot` の登録を所有する。同じrun内の同名は重複エラー。明示の `replace` は受付時点の同名候補を同じIDの新世代にし、新しいportと `registered` をセットする。停止済みでも同じ動作となる。置換は名前を使い、現在runで受付された置換の並び順に反映する。停止は現在の世代を照合して新しい世代と `stopped` を返す。既に `stopped` なら、現在世代の停止は停止状態を維持して世代だけを更新する。削除も現在世代を照合する。旧世代による停止・削除は現在の候補を更新しない。停止済みも一覧と枠に含め、1ペイン8件・1台32件の制限は新規登録だけに適用する。
- 登録の要求を処理する実行先のbind済み管理portを既存の起動設定から渡し、登録時に拒否する。他のRustサーバーのportを列挙する現行の仕組みは研究の範囲で見つかっていない。今回の候補はループバック接続先のportとして保持する。後続の転送を受け付ける段階で管理対象を再照合する。
- 通常WSのログインと接続、指定されたworkspace・pane・runを検査する。選択機器はその現在TerminalClientのBで同じ検査をする。ペインソケットは所有OSユーザー・資格・現在runを既存のGateで確認する。現行のrun・接続を確かめる同期点で状態を読み書きし、公開前にも元の接続を照合する。
- ペイン自体の停止・再開・削除とサーバー終了で、旧runに属した候補を失効させて容量を回収する。候補を削除したときは、その候補の枠だけを回収する。登録はメモリ内に保持し、再起動時は新しい候補として登録する。公開に失敗しても確定済みの置換・停止・削除を自動で再送しない。一覧で現在の結果を確認できる。
- WSのエラーは現行の固定形式で返す。無効な入力と管理portは `invalid_request`、接続の認証失効は `authentication_required` または接続の終了、現在対象にない候補は `preview_not_found`、runや世代の不一致は `preview_changed`、同名登録の衝突は `preview_name_exists`、上限超過は `capacity`、内部で確定できない場合は `unavailable`。ペインソケットの現行資格の失効は既存の `stale_pane` の結果を使い、操作の結果は同じ固定コードを用いる。候補データは受理した型の欄だけを出力する。

## 受け入れ基準と試験

- AC1: 隔離した実PTYで配布CLIを呼び、登録・一覧・同名拒否・置換・停止・削除のID、世代、状態とportを確認する。固定版の `PreviewService.test.ts:16–23` のケースを再現し、名前0・80・81 UTF-16単位、大小文字、port 0・1・65535・65536と実際の管理portを試す。別のループバックアプリを隔離して、登録中の接続受付数を0と確認する。
- AC2: 実ペインとログイン済みWSから同じ一覧を確認し、他ペインの資格で同じIDを変更できないことを観測する。9件目と33件目の新規を拒否し、枠が埋まった状態でも明示置換は成立する。古い世代による停止・削除で `preview_changed` を返して新世代を保持し、旧runと新runそれぞれで旧IDを使った結果、再起動後の空の一覧と空いた枠を確認する。停止済みも枠を使い、現世代で再停止すると新世代、置換で `registered` に戻ることも確認する。 `scripts/smoke_pane_invocation.py` のrunテストと同じ実行・認証を使う。
- AC3: `scripts/smoke_agent_conversation.py::open_scope` に倣いA/Bを実OpenSSHで結び、同じ名前・異なるportの候補を別のrunに持たせる。Bの置換・停止でAを変えず、切断前に有効だった旧scopeは以後一覧・変更とも拒否される。再接続後にBの既存候補を読んで置換し、元IDと新しい世代を確認する。状態変更の受付前に切断した試験は、新scopeで同じ候補に効果が無い。Bの確定後で応答だけ届ける前に切断した試験は、元WSには成功を返さず、新scopeで一覧から一回分の効果を確認する。既存の端末連携、質問・表示も回帰試験を通す。
