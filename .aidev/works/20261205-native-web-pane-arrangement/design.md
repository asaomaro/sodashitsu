# 仕様 — Webで同じタブの端末配置を整理する

## 概要

Linux の通常 Web で、現在の端末のツールバーに「配置を変える…」を置く。同じタブの端末を相手に、入替え、相手の上下左右への移動、相手を閉じて場所を引き継ぐ置換を、選択・影響確認・確定の順で行う。 [要件](requirements.md) [調査](research.md)

## 設計方針と対象範囲

- **T1** は通常 HTTP への Arrange 登録、normal grant の境界と関連する既存試験。Rust の配置計算、PTY 終了、保存、TUI の経路と wire は既存のまま使う。
- **T2** は現行の画面取得と通常 Web の通信・操作記録を使う配置フォーム。Web の分割線による比率調整と別タブ移動は各既存の入口を使う。ドラッグによる配置、遠隔 machine、他 OS、ページ再読込みをまたぐ操作記録は対象外。
- **T3** は実ブラウザの fixture・正式 smoke の入口と `docs/web.md` の利用手順。既存の owner、画面、保存の境界内で完結するため独立 architecture 工程は不要。

## 依拠する既存の事実

- `crates/server/src/runtime/http.rs::router, local_terminal_router, receive_body` が公開とローカル TUI の入口を分ける。`http/pane_transfer.rs::manage`、`panes/pane_transfer.rs::transfer_inner`、`lifecycle.rs::ConnectionGrant::is_normal_for` に通常 grant の境界がある。ローカル TUI の資格情報はこの判定を通る。 [権限の調査](research.md#判明した事実と実装アンカー)
- `panes/pane_transfer.rs::capture_transfer_screen` は `panes/pane_arrangement.rs::screen` を直接使う。`panes/pane_arrangement.rs::arrangement_inner, arrangement_plan`、`crates/domain/src/operations.rs` の配置用 `Edit`、`panes/topology.rs::apply_change_report` が配置の照合・変更・保存を実行する。TUI の `crates/tui/src/connection/pane_arrangement.rs::classify` は Before / After の整合確認の実装例。
- `web/src/client.ts::transferConnection, transferHttp`、`web/src/pane-transfer.ts::screen, capture, equal`、`web/src/pane-transfer-operation.ts::PaneTransferOperation`、`WorkspaceSession.vue::transferProjection, transferFinish, inputBlocked` と `PaneTransferDialog.vue` が画面取得、1 件の操作記録、入力とフォーカスを扱う。 [前 work の受入範囲](../20261204-native-web-pane-transfer/acceptance-scope.md) [ダイアログの比較](research.md#web-ダイアログの比較)

## インターフェース / データ構造

- **画面取得**は既存の `POST /api/v1/terminal/move-pane/screen` に `{workspace_id, tab_id, selected_pane_id}` を送り、`{screen, layout, zoomed_pane_id, terminal_ids}` を得る。Web で digest を生成する処理は不要。
- **配置**は通常 Linux HTTP の `POST /api/v1/terminal/arrange-pane` に既存 `ArrangementRequest` の `begin(screen)`、`prepare(before, intent)`、`apply(plan)`、`verify(expected)` を送る。要求上限は既存の 128 KiB。`http.rs::admit` を通し、単一の `soda-connection-id` と同じ通常ログイン cookie による live grant、JSON を検査する。`http/pane_arrangement.rs::manage` と `panes/pane_arrangement.rs::arrangement_inner` で Transfer と同様に明示 normal grant 検査を行う。前者は通常公開と TUI で共有する。既存の HTTP 200 `{status:"ok",result}` と型付きエラーの形を維持する。型の定義は `crates/protocol/src/local_tui.rs::ArrangementRequest, ArrangementResult, ArrangementReply`。
- **Web の通信と検証**は既存の bounded HTTP、同一 origin の cookie、WS UUID・epoch・ready の前後確認を共有する。画面要求は既存の 1 KiB、成功応答は 128 KiB、エラーは 8 KiB を上限とする。配置の outer、result、witness、plan、peer はキー・tag・型を厳密に検査し、要求に対応する `begun` / `prepared` / `applied` / `verified` だけを受け取る。共通の screen 検証を使い、必須 nullable、非 nil 正規 UUID、32 個の 0〜255 の digest 要素、候補・可視 run の上限と重複、UUID 順の `visible_runs` を検証する。
- **操作記録**は同じログイン中のページメモリに配置操作を 1 件保持し、フォームの開閉とフォーカス所有を別に扱う。元の投影、source の実行状態、選択の世代と要求番号、画面を開いた世代、接続、段階、Begin の witness と候補、確定する intent と plan または結果を持つ。既存の record 同一性と同期 `reserve` を再利用する。配置の状態遷移は `WorkspaceSession` と専用 dialog に収める。

## 振る舞いの詳細

1. **開く。** 通常 Web の選択中の端末から開く。既存の `transferProjection` 相当で workspace/tab/source、レイアウト木、共有 zoom、端末 ID、保存済み focus、可視端末の status と描画済み run を捕捉する。通知用のローカル zoom と共有表示の不一致、status 未確定、現在の run が未描画なら更新を案内する。未送信の入力を破棄し、フォームを開いて画面取得の応答を投影と比較する。record・画面・接続・選択世代と要求番号の一致を送出前と応答後に確認してから、得た `screen` を Begin に渡す。
2. **選ぶ。** Begun の `before` は要求画面と編集接続に一致することを確かめる。source と peer の所属・一意性、可視状態と可視 run が整合し、peer の列が現行レイアウト木の `first` → `second` の端末葉順から source を除いた列に一致することを検査する。操作、peer、辺移動時だけ上下左右を選ぶ。候補にはラベルまたは端末の呼び名、識別できる ID、稼働／停止を表示し、zoom で隠れた相手にも表示状態を添える。相手なしでは確認へ進めない旨を示す。確認に進むと、選択内容を現行 intent として Prepare に渡す。
3. **確認する。** Prepared は Begin の before と選択した intent が一致し、After の編集接続・workspace/tab/source・`input` が維持され、layout digest が変わり、保存済み focus が source になることを確かめる。予約 split UUID は MoveEdge のみ必須。Swap / MoveEdge は同じ可視 run を保つ。Replace は peer を After から除き、Before で可視だった存続 run を維持する。zoom 解除で新たに見える存続 run を許す。確認には移動の相手と辺、置換時は残す端末と終了する端末の ID・名前・稼働状態、相手の終了と拡大解除の影響を表示する。「戻る」で plan を破棄し、選んだ内容を編集できる。
4. **一回確定する。** 確認画面の専用ボタンを使う。置換の最終ボタンは相手を閉じることが分かる文言にする。現在の record・段階・画面・接続・選択を再検査し、最初の await 前に `reserve` して Apply を 1 回送る。Rust が before と計画を再計算するので、確認後に peer の run が変わったときは通らない。確定前の取消は記録を破棄する。送出後の「閉じる」はフォームとそのフォーカス権を閉じ、処理中と結果の記録を残す。ツールバーの入口から同じ記録を確認でき、処理中・照合中・結果不明の記録から新しい Apply は起動できない。
5. **結果と描画を確認する。** `Applied` は返された After が plan.after と一致することを検査する。Apply または Verify で結果が確認できたら既存 `refreshState` と pane の status・view 購読を使う。元の選択が続いている場合は、現在表示するタブのレイアウト木・zoom・端末 ID を既存画面取得で構造比較し、取得した `screen` を After.screen と照合する。source の初期 status/run を `currentPaneStatus` で確認し、稼働中なら同じ run が現在の view に描画済みであることを既存 `refreshGraphPaneStatus` と描画記録で確かめる。停止中なら `input: null` の source を保持する。現在の描画を確認できない場合も確定済みの結果は保持し、端末表示を確認できなかったことを伝える。
6. **フォーカスを戻す。** `showModal()` と既存の背景ブロックを使い、開いたら見出し、確認に入ったら「戻る」に移す。確認時の移動は準備前の focus 所有と、次の描画での同一 dialog・段階・focus 世代を確認する。送信・復帰中は確認段階のフォーカスされた DOM を保持し、操作は `aria-disabled` と段階判定で止める。Tab 循環、可視の取消／閉じる、Escape を提供し、IME 変換中の Enter/Escape、キー・paste・wheel・pointer の背景への伝播を止める。取消時は起点が有効で focus が競合しない場合に戻す。成功時は同じ操作、対象、接続、選択要求、開いた画面、focus 所有が継続している時だけ閉じて同じ source に戻す。閉じる直前と DOM 更新後に所有と同じ view を再確認し、稼働中なら入力欄、停止中なら見出しへ移す。途中でフォームを閉じた、別選択した、失効した場合は結果表示だけを更新する。

## エラー処理 / 異常系

- `400 invalid_input`、`401 unauthorized`、`409 target_changed`、`429 busy` は現在の接続で status と `{status:"rejected",code}` が一致した場合に型付き拒否として扱う。保護された view を含む変更も現行の `target_changed` を使う。送出前の画面・選択・接続変更や拒否時は、現在の対象を確認してやり直せるよう案内する。確定前の古い応答は現在のフォームへ反映させない。
- Apply を HTTP に渡した後のタイムアウト・切断・不正または不一致の応答、古い接続の応答、`503 outcome_unknown` は結果不明。閉じても plan を保持する。「結果を確認」は操作記録から同期予約し、同 login の現在の normal WS 接続で、保存した旧 `plan.after` の `verify` だけを送る。旧編集 UUID は After 内のまま送る。物理再接続後も Apply は再送しない。Verify が不一致・失敗なら現状態を読み、source・peer の現在の状況を示し、結果不明を維持する。配置や相手の有無だけで成功や拒否へ変更しない。
- ログアウト・`auth_required` への移行やセッションの終了で record とフォームを消し、古い応答の反映と復帰を無効にする。同 login の単なる再接続では送出後の記録を保持し、現在の接続で照合できる。

## ドメイン固有の考慮と検証

Rust owner が配置と UUID/run の保持、置換対象の停止・回収、保存を担う。通常 Web の公開検証には既存の `private_arrangement_plan_binds_grant_and_preserves_runs` の末尾を更新し、通常 login の grant と現行 `stopped_applied.result.after.screen` で Begin を確認する。明示 normal grant、同接続の制約、配置の DTO と操作記録を変更範囲の単体・対象試験で一度検証する。

コミット済み別 worktree の正式 smoke は、実ブラウザの選択・取消・Swap / Edge と同じ run の入出力、Replace の終了対象と保存／再起動時の復元、応答喪失・物理再接続と一回の Verify を 2〜3 ケースに収める。停止 source・IME・古い応答・背景入力は関係するケースに含める。DOM とブラウザの実通信を利用操作の証拠にし、state と status は UUID/run、終了、永続化の裏取りに使う。再起動後は配置の復元を確かめる。権限と操作所有を taskcheck、fixture と手順は cross、差分全体と証拠は fresh final、修正は該当差分の再レビューを行う。 [検証範囲の判断](decisions.md)

## 受け入れ基準との対応

- AC1: ツールバーの選択から得る screen と Begin の同タブ候補を使い、選んだ操作・相手・辺を確定する。After と現行の描画で存続と配置を確認し、候補なし・変更・拒否を案内する。
- AC2: Begin の source/peer と Prepared の置換計画から確認を表示し、専用ボタンで Apply する。Rust の全 slot witness と再計画で更新済み run を拒否し、計画の peer だけを閉じる。
- AC3: Applied/Verified の After、通常 state と source の status・描画済み run を確認して同じ source の入出力または停止見出しへ戻る。通常保存から再起動時の配置を復元する。
- AC4: login cookie と WS UUID/epoch、元の screen、Before/After を照合する。応答が失われた場合は閉じても保持する plan.after を現在の接続で Verify し、auth リセットで記録と応答を無効にする。
- AC5: 公開する現行 Arrange と既存 screen を使い、型付き拒否と不明を分ける。TUI の wire、Web の通常 PTY、比率調整、別タブ移動は既存の入口を使う。
- AC-I1: 端末ツールバーから開き、送出前は取消/Escape、送出後は画面だけを閉じる。記録の段階から処理中・拒否・成功・不明を再表示する。
- AC-I2: 選択値から Prepare を作り確認を表示する。独立した確定ボタンから同期予約した plan のみを Apply し、取消では送らない。
- AC-I3: ネイティブの選択部品、ボタン、Tab 循環で全操作を扱い、変換中のキーを確定や閉鎖へ渡さない。
- AC-I4: dialog の見出しと「戻る」に順に focus し、After と source の描画、接続・選択・画面・focus 所有の一致から入力欄または停止見出しを選ぶ。
- AC-I5: `showModal()` と `managementOpen/inputBlocked` でフォームイベントと背景を分離し、照合した選択・run・view の既存制御により入力を再開する。
