# 調査 — Webで同じタブの端末配置を整理する

対象は Rust main `26055253`。固定 TypeScript 版の挙動と APG・MDN の規範は [一次照合](primary-notes.md) による。

## 調査の問い

- 既存の配置 API は、同じタブの画面・候補・実行をどのように照合し、変更と結果確認をどこで行うか。
- 通常 Web に公開する権限境界と、前 work の画面取得・送信・操作記録・フォーカス処理をどこまで共有できるか。

## 判明した事実と実装アンカー

| 対象 | 現行の振る舞いと参照先 |
| --- | --- |
| 画面取得 | `crates/server/src/runtime/panes/pane_transfer.rs::capture_transfer_screen` が `pane_arrangement.rs::screen` を直接使い、`ArrangementScreen`、レイアウト木、zoom、端末 ID の昇順を一緒に返す。`ArrangementScreen` は workspace/tab/source、レイアウト digest、可視で稼働中の `(pane_id, run_id)` の UUID 順、選択中の入力先または `null`、保存済み focus を持つ。レイアウト digest は木・zoom・端末 ID 集合から Rust が算出する。`crates/protocol/src/local_tui.rs::ArrangementScreen`、`crates/domain/src/model.rs::terminal_layout_digest`。 |
| Begin の候補 | `crates/server/src/runtime/panes/pane_arrangement.rs::arrangement_inner, leaves, peer` は画面一致を確認し、現在の tab のレイアウト木を `first` → `second` の順でたどる。端末の葉から source を取り出し、残りを順序付きの `peers` として返す。`tab.panes` の登録順は葉の順を表さない。各候補に UUID・整形済み任意ラベル・`running`・`visible` があり、zoom に隠れた peer も列挙する。source は選択中の可視端末で、停止中も `input: null` で扱える。 |
| Prepare / Apply | `crates/protocol/src/local_tui.rs::ArrangementRequest, ArrangementResult, ArrangementPlan` は `begin(screen)` → `prepare(before, intent)` → `apply(plan)`。`pane_arrangement.rs::witness, arrangement_inner, arrangement_plan` は、tab 全体・保存済み focus・全端末 slot の観測（非表示分を含む）・編集接続 UUID を照合する。Prepare は副作用のない計画を返し、MoveEdge の新しい split UUID を予約する。Apply は同じ編集接続で before と計画全体を再計算し、一致した時だけ `apply_change_report` を呼ぶ。選択が同じでも peer の run が変われば古い計画は通らない。 |
| After と置換 | `crates/domain/src/operations.rs` の `Edit::SwapPanes` は葉を交換し、`Edit::MovePaneToEdge` は source を外して peer の指定辺に挿入する。両方とも削除なしで zoom を維持し、保存済み focus を source に置く。`Edit::ReplacePane` は入替え後に peer を除き、zoom を解除して source に focus を置く。`pane_arrangement.rs::arrangement_plan` は追加なし・置換時だけ peer 1 件の削除を確認して予測 After を作る。`panes/topology.rs::plan_edit, apply_change_inner` が保護された view の変更を拒否し、削除対象の slot だけを停止・回収して、通常の保存と公開を行う。 |
| After の可視実行 | `crates/tui/src/connection/pane_arrangement.rs::classify` は source の `input` が同じことと、Swap / MoveEdge の `visible_runs` 一致を検査する。Replace では終了対象が After に見えず、Before で可視だった存続実行がすべて残ることを検査する。zoom 解除で隠れていた稼働端末が After に加わることがある。 |
| 不明結果 | `pane_arrangement.rs::arrangement_inner` は適用後にも実測 witness と予測 After、grant の有効性を確かめる。反映後の読み戻し不一致・接続失効や適用処理の失敗は `outcome_unknown`。停止後に保存が失敗する場合もあるため、古いレイアウトの表示だけでは不実行を証明できない。`verify(expected)` は Before / After の witness を読み取り照合する。現在の有効な接続を使い、旧編集 UUID は `expected` 内に保持する。Prepare / Apply の編集 UUID 一致条件は Verify に掛からない。 |
| HTTP と権限 | `crates/server/src/runtime/http.rs::router, local_terminal_router, receive_body` で `/api/v1/terminal/arrange-pane` は Linux のローカル TUI ルートにあり、通常 Web のルートには `/api/v1/terminal/move-pane` とその `/screen` がある。Arrange の POST 上限は既に 128 KiB。`http/pane_arrangement.rs::manage` は cookie のセッションと `soda-connection-id` の live grant、JSON を検査し、現在の HTTP 契約は `invalid_input` 400、`unauthorized` 401、`target_changed` 409、`busy` 429、`outcome_unknown` 503。保護された view の競合も `target_changed` に写る。`http/tab_management.rs::failure`、`panes/pane_management.rs::rejection`。 |
| grant の区別 | Arrange は owner 側で `grant.check()` と編集 UUID を検査する。Transfer はさらに HTTP と owner の両方で `is_normal_for(&shared.clients)` を使う。`crates/server/src/runtime/lifecycle.rs::ConnectionGrant::is_normal_for` は Clients の所有を確認し、固定 machine actor の bridge secret を除外する。ローカル TUI の `auth/state/local_terminal.rs::issue_local_terminal` は `Secret::from_bytes` を使うためこの判定を通る。`runtime/http.rs::session` の actor 分岐は cookie と別の経路。 |
| Web の画面と送信 | `web/src/components/WorkspaceSession.vue::transferProjection, transferCurrent` は現在の選択・選択要求・接続と画面を捕捉し、共有 zoom、可視 status、同じ run が描画済みの view を照合する。`web/src/pane-transfer.ts::screen, capture, equal` は画面取得結果と DOM 側の投影を構造比較する。`web/src/client.ts::transferConnection, localManagementConnection, transferHttp, http` は normal WS UUID・epoch と ready を前後で確認し、同一 origin の cookie、接続ヘッダー、サイズと型を検査する。 |
| Web の操作記録と入力復帰 | `web/src/pane-transfer-operation.ts::PaneTransferOperation` は record の同一性と同期 `reserve` で送信／照合を一回に絞り、送出後はフォームを閉じても一件を保持する。`WorkspaceSession.vue::applyTransfer, verifyTransfer, transferFinish` は現在の接続で旧 After を照合し、認証失効で記録を破棄する。成功時は state・source の status/run・描画を更新し、dialog の所有、選択と focus の世代が一致したときに、稼働端末の入力欄または停止端末の見出しへ戻す。`otherDialogOpen, managementOpen, inputBlocked` と `client.discardInput()` が背景入力を分離する。 |
| 既存の比率調整 | `web/src/components/PaneLayout.vue::commit` → `WorkspaceSession.vue::resizeSplit` → `client.edit({op:'resize_split',…})` が、分割線とキーボードからの比率調整を提供する。[利用手順](../../../docs/web.md) |

## Web ダイアログの比較

| 既存部品 | 開く・閉じる・確定 | フォーカスと背景入力 |
| --- | --- | --- |
| `web/src/components/PaneTransferDialog.vue` | `showModal()` と初期見出し。可視の取消／閉じると `cancel` イベントで閉じ、選択 → 確認 → 明示確定。結果不明時は照合ボタンを出す。 | Tab 循環と変換中 Enter/Escape の抑止。キー・paste・wheel・pointerdown を遮断する。確認の「戻る」への移動は、遷移前の所有、dialog DOM、段階と focus の世代を再確認する。完了時の復帰は `WorkspaceSession.vue::transferFinish`。 |
| `web/src/components/AgentForkDialog.vue` | `showModal()` と初期見出し。可視の閉じると `cancel`。分岐は form submit に依存せず、押せる状態で明示ボタンを使う。 | `keyboard` の Tab 循環と変換中 Escape 抑止、キー・paste・wheel 遮断。`ownsFocus` と `WorkspaceSession.vue::closeFork, openForkChild` が、取消と明示した次の作業への移動を扱う。 |

APG・MDN の内部 focus、Tab 循環、Escape、可視の取消、起点または次作業への復帰には両方に実装例がある。配置では段階付き確認と操作記録が必要なため、Transfer の確認 focus と完了時の所有確認を基準にできる。前 work では実ブラウザで確認の「戻る」への focus 不足が再現され、修正後に確認済み。 [前 work の受入範囲](../20261204-native-web-pane-transfer/acceptance-scope.md)

## design への申し送り

- **T1 通常 HTTP と権限。** Linux の通常ルーターに現行 Arrange API を登録し、Transfer を手本に HTTP と owner で明示 normal grant 検査を行う。既存ルート・body 上限・拒否の形を利用する。`crates/server/src/runtime/bridge/local_tui/tests/pane_arrangement.rs::private_arrangement_plan_binds_grant_and_preserves_runs` 末尾の通常 Web `NOT_FOUND` 期待は同じ task で公開 Begin の検証に更新する。直前の `stopped_applied.result.after.screen` を用い、通常 login cookie と live lease は `http/pane_transfer.rs::web_pane_transfer_screen_begin_and_guards` を参照する。固定 actor の拒否は `bridge/service_tests.rs::web_pane_transfer_rejects_bridge_fixed_grant` が起点。
- **T2 Web の配置操作。** `/move-pane/screen`、既存の画面取得・投影・構造比較・同一接続 HTTP・一件の操作記録を小さく共有する。配置固有の検証は `Arrangement*` の現行型に従い、候補をレイアウトの葉の順で示す。置換確認には Begin の source/peer の名前、ID、稼働状態、終了する相手と残る端末を表示し、Prepare した plan だけを明示確定から送る。Apply が不明なら保持した旧 After を現在の同 login 接続で Verify し、未一致は不明と現在の状況を案内する。自動再送は必要ない。
- **T2 の描画と focus。** state を再読し、現行 tab のレイアウト・zoom と After、source の選択・status/run・描画を照合する。置換の After は zoom 解除による可視実行の追加を許す。既存の view と status 購読を使い、同じフォーム・選択・focus の所有が残る場合に限り、稼働 source の入力欄か停止 source の見出しへ戻す。選択、確認、照合のキー操作と背景抑止は既存の dialog パターンに合わせる。Web 既存の比率調整と別タブ移動は現行の操作を使用する。`Resize` は既存 API の一部として維持し、今回のフォームは Swap / MoveEdge / Replace の入口を提供する。
- **T3 fixture と手順。** `web/tests/web-pane-transfer.spec.ts` と `web/tests/harness.ts` の実ブラウザ手順を利用する。正式別 worktree で 2〜3 ケースにまとめ、①キーボードによる取消と交換・辺移動、DOM の配置・入力隔離・同じ run の echo、②置換の影響確認・相手だけの終了・配置の再起動復元、③応答喪失と物理再接続後の一回の照合・遅い応答の無介入を確認する。停止 source の見出し復帰と古い peer run の拒否は関係するケースまたは変更部の単体試験で確認する。`docs/web.md` を利用手順の起点にする。変更機能の単体試験は一度実施し、権限と操作所有を独立点検し、最終差分と修正には fresh final と再レビューを掛ける。検証範囲は [判断](decisions.md) の D4 に従う。
