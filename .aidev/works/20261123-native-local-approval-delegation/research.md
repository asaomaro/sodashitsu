# ローカル承認委任の事前調査

固定TypeScript 176b20258b2082fa92b70abebc07e08e3023caef の `packages/client-core/src/graph/message.ts:163` は、元のラベル・ペインID・限定された画面末尾を出し、notify は人だけに任せ、delegate は監督役に `sodactl agent send-keys` を案内する。 `packages/server/src/graph/GraphEngine.ts:547` は承認待ちが解けた配送を取りやめ、文面取得の後にも線と停止と上限を確認し、成功した送信を履歴と回数に数える。 `docs/agent-graph.md:391` は既定の通知と人向け通知の独立を定める。固定CLIの `withSession.ts` は明示された認証か個別のログインキャッシュを使う。 `packages/server/src/panesocket/paneSocket.integration.test.ts:351` は通常の任意キー送信を pane socket が拒むことを確認している。

Rustの `crates/domain/src/graph_links/trigger.rs:38,114,208` は設定モードを保存し発火候補を区別する。delegateを配送可能にする型、回数の予約、文面は未接続。`graph_jobs.rs` のread_graph_material/admit_graph_deliveryで既存の有限末尾、同じ承認の再確認、現在の両端、確定保存、本文とEnter、履歴、返金が利用できる。`graph_delivery.rs` の規則ゲートと `authority.rs` の物理書込み境界も同じものを使う。GRAPH_BODY_BYTESと出力サニタイズを維持する。現行の承認通知・承認トリガ・人への通知を壊さない。

Rustの通常CLIキーはセッションが必要。`panes/hub.rs:677` は端末起動時の SODA_SESSION / SODA_TOKEN を既に明示的に外す。`runtime/pane_invocation.rs` は同じUIDを確認してoperationを閉じた列挙で振り分け、現在runのcapabilityとペインで認可する。通常管理のキーはこの入口に載せない。委任先をそのまま稼働させる場合は、通常ログインの資格を引き渡さず、選定した受取端末から元の同一承認回だけに返答できる経路を設計する。別のrun・ペイン、任意文字列、汎用の管理操作、他機器には権限が及ばない。公開IDを単独の権限にせず、受取ペインの現行capability、元と先のrunとinstance、元の承認回、規則と期限（停止・端点・再起動含む）まで照合する候補。物理入力は既存の前面プロセス/未読出力/実PTY所有者を再利用し、回答自体の上限と実行済みを混同しない。先へ通知を完全に送れない場合に有効な応答を残さず、一部／結果不明で反復を許さない。

懸案は許可する返答の集合と固定版コマンドとの差。任意の複数キーでは承認の後の別入力も可能なので、既存の画面検出が判定できる固定の承認・拒否操作から始める案を、現行のCodex/Claude/Copilotのscreen fixturesと fixed TS の正負テストで照合する。対応するエンジンや画面を保証できない場合も、既存の人への通知は維持する。recipient actorと競合しないscopeの構造は research/design/doccheck で固める。検証には隔離サーバーと実PTYを使う。

## 実装アンカー

- 固定版の `GraphEngine.test.ts:420` に、1秒保持、元の画面末尾、委任の答え方、規定回数と履歴、制御文字除去がある。固定CLIはペインとinstanceを通常セッションから決める。Rustではこの広い資格を監督役の端末へ渡さず、一回の局所操作にするのが認証モデル上の差になる。
- `crates/agent-observation/src/detect.rs:299` および `detect/tests.rs:144` はCodex/Claudeの既知の4行を確認する。既定の「Yes」にカーソルがありEnterで確定、Escapeで取消の形を判別する。追加エンジンの広い `ScreenBlocked` は、入力できるキーを保証しない。
- `crates/server/src/runtime/panes/owner.rs` の `GraphMaterial` と `read_graph_tail` には承認待ちの物理端末・前面・画面・未読0と `OutputStamp` がある。 `GraphSelection::lock_observed` と `Activity::graph_observed` はrun、観測世代、agent_id、および元の `Cause::Approval(round)` を照合する。 `graph_jobs.rs` の `finish_or_refund` が完全・一部・不明と受領を区別するため、返信の有効化にはこの結果を使う。
- `crates/pty/src/linux/mod.rs` の `OutputStamp::with_current` は別PTYへ入力するとき元の出力のロックを短時間確保する。同じPTY自身の返答writerへこのclosureを入れると、writer自身が既に同じ出力ロックを保持しており、try_lockが失敗し続ける。元の所有者で当初のstampと現在の世代・同じPTYを照合して既存の `InputGate` に固定し、実writeは既存の世代とFIONREADで守る構造を使う。新しいwire要求からstampを構築させない。
- `crates/server/src/runtime/pane_invocation.rs` の `Authenticated` は同一UIDを経た1要求で、 `hub.rs` の `invocation_slot` がcapabilityと現在のrunを照合する。呼出し元のUID確認と元・先の現行前面確認は別の証拠になる。通常管理WSの `agent_send_keys` でこの入口を利用できないことは前スコープの配布試験で確認済み。
- `web/src/components/GraphLinksPanel.vue:454` にすでに通知と委任の選択があり、 `GraphEdges.vue` は委任を印で表示する。確定保存される既存のRuleを用いる。別の選択肢や認証データの入力を画面に追加する依存はない。
