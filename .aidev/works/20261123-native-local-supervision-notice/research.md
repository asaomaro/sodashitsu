# 調査 · ローカル監督役への知らせ

固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` を読み、待機、集約、再起動、同じ先への入力順をRustの現行コードと照合した。

## TypeScriptの挙動

| 一次資料 | 実装から確認した点 |
| --- | --- |
| `packages/server/src/graph/SupervisorNotifier.ts` と同テスト、`packages/client-core/src/graph/defaults.ts` | 配下の識別子集合が変わるたびに2秒を数え直す。監督役の現在状態と停止で送信を待つ。新規グループは保留から始まり、起動時の保存済み構成は通知済みとして基準を置く。監督役の交代だけは再送の理由にならない。 |
| `packages/server/src/graph/GraphEngine.ts` の `bySupervisor`、`supervisorPaused`、`applySupervisor`、`notifySupervisor` | 線を宛先でまとめる。全体停止または全線停止で保留。送れるときは部分停止中の線も含めた配下の案内を一度送り、配送結果は現在の各線に記録する。上限の予約は通常の発火配送で使い、この案内では行わない。最後の線を外したグループは削除する。 |
| `packages/client-core/src/graph/message.ts` の `supervisorNotice` と同テスト | 配下の表示名、識別子、分かる種別、位置と操作を載せる。名前を単行に整形してから使う。現行Rustで配布している `agent get` と `agent send-keys` を案内できる。通常管理資格の扱いは既存のCLIと同じ。 |
| `docs/agent-graph.md` の「線と動き」「一時停止」 | 配下の顔ぶれが変わった場合にまとめて待機中の監督役へ知らせる。起動前からあった線は通常再起動で重複配送しない。実際の案内は通常の端末プロンプト。 |

TypeScriptの実行中の再試行は切断も含む。Rust側は物理の部分書込みと結果不明を区別できる。再試行の判断に、同じ入力をもう一度送ってよいかを判定できる未書込みの結果を用いる。

## 実装アンカー

- `crates/domain/src/graph_links.rs` の `Document::view`、`View::observation_panes`、`View::triggers`。現在構成から両端の存在する線を取り、トリガ状態と配信上限を組み立てる。既存の監督線は構成にあり、トリガの抽出で対象外となる。グループは同じ現行の線から計算できる。配下を含めて最大512線。
- `crates/domain/src/graph_links/message.rs` の `inline_name`、UTF-8境界と配送予算。案内は制御文字を除き、現在の配布入力の16 KiB枠を守る。最大数の配下を一度に列記できない場合は省略件数を示す。表示名や出力をCLIの引数として組み立てる必要はない。
- `crates/server/src/runtime/panes/hub.rs` の `publish_graph_links`、`refresh_graph_owners`、`graph_observed`、`run`。起動時のロードも通常の確定出版も単一Hub。既存ののみ込みとPTYの所有者付けを使い、構成変更と普通の端末操作を同じ順序で扱う。
- `crates/server/src/runtime/panes/graph_sampling.rs`、`graph_delivery.rs` の `observed`、`busy`、`advance`。現行で全体に一件のサンプルを実行し、開始の間隔は250 ms。監督の対象が多数でも専用の観測ワーカーは増やさず、保留中の宛先の観測を共有する。配下の種別は同じrunの現在の観測や既存の報告で判明したときだけ載せる。
- `crates/server/src/runtime/panes/{graph_jobs.rs,owner.rs,owner/observation.rs,graph_delivery/authority.rs}`。既存の待機画面再確認、前面の実イメージ証明、出力世代、手動入力での失効、有界の本文とEnterと物理結果を監督の宛先にも適用できる。現在のトリガ権限は入力対象と二端の原因を結ぶため、監督では保存構成と宛先を証明する。配下が停止中でも一覧から消える条件にはならない。
- `crates/server/src/runtime/panes/graph_history.rs` の `History::record` と通常購読。現行の線IDと物理結果で履歴に反映できる。監督は上限の予約を使わない。既存の履歴・線のため、Vueへ新規画面や新規RPCは要らない。

## 検証方針

固定外部ツリーから配布ビルド。実PTYに録った本文とEnter、管理WebSocketで履歴・確定構成・停止を確認する。時刻を明示した単体試験で2秒と基準を固定する。現在のグループを失効させた後で旧書込みを行う対照と、再起動基準を故意に保留にする対照を使い、物理検証が誤配送を検出できることを確かめる。
