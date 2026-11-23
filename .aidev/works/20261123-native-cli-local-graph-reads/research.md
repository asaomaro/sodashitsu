# 調査 · 同じグラフを配布CLIで読む

## A1 固定TypeScript

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/cli/src/commands/graph.ts::perform` はshowで構成を読み、historyで通常管理の履歴を読む。 `lookupLinkRef` は完全IDをそのまま使い、部分IDの場合だけ現在の線から一意に解決する。`formatLinks` と `formatHistory` は線・対象・状態、履歴の時刻・線・結果・理由・本文を表にする。本文の表示は短く引用する。固定文書は `docs/sodactl.md` の「連携のグラフ」。

## A2 現在のRust APIと資格

- `runtime/ws/graph.rs::start/respond_projection` と `runtime/panes/graph.rs::observe`。通常の管理WebSocketで `graph_links_get` が現在の線の確定設定、`graph_read` が現在の構成と担当を返す。 `graph_history` は完全ID、1〜6400件の入力、現在の線、レスポンスの有界な接頭部分を扱う。保存上限は線ごとに50件で、完全IDの未存在は空の履歴。画面にも使われる現在値。既存のAPIは[先行受入](../20261123-native-local-graph-run-events/test-result.md)。
- `crates/sodactl/src/{client,machines,ws_client}.rs`。現在のURL・CA・セッション、Originを持つWSアップグレードを既存部品で使える。 `client::unauthorized` は `AuthenticationError` と終了3、`Failure::input` は終了2、`client::network` は終了1。通常の配布CLIと正規の資格は[先行受入](../20261123-native-cli-agent-reads/test-result.md)。
- `crates/management-client/src/lib.rs::Method/Socket::call`。型がリクエスト・応答バイト・ノードの上限を選ぶ。履歴と線は既定512ノードでは受信できる正当な全域が狭い。現行サーバーのバイト数は `runtime/ws.rs::STATE_BYTES`、Domainの `MAX_DOCUMENT_BYTES` に8192を加えた量。 `params: null` はGraphReadとGraphLinksGetでは既存の `Option<Value>` の省略扱い。
- `web/src/{agent-graph,graph-links,graph-history}.ts` の厳密な読取りは今の運用契約を確認する入口。管理のRust CLIも現行のUUID、担当、線、時刻、履歴の形を検証する。サーバーの統合形を新設する必要はない。

## A3 検証

`crates/sodactl/tests/server_client.rs` は配布sodactlの呼出しと失敗コードを通常のサーバーや限定応答のfixtureで確認する。固定版の外部検証では先行作業の隔離サーバーと、管理WSで線を作り、元のCodexの画面を描き、受け手の実PTYの本文とEnterを読んだ経路を使える。閉鎖タイミングと曖昧な固定IDは、同じ応答順を使う隔離fixtureで再現する。
