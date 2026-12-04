# 連携状態の事前調査

一次根拠と直読対象は[primary-notes.md](primary-notes.md) P1〜P8。

## 確認した事実

固定TSの表/JSON一覧とCLI検出・登録/不足の分離を利用操作として維持する。Nodeの旧script/旧path/旧保存の探索は持ち込まない。Native現在のフック報告はClaude Code・Codex・Copilotの3種なので、この3種の所定user JSONを調べる。ファイルの存在だけや文字列の部分一致を導入の根拠にせず、現在のreport-hook argv、イベント、matcherを照合する。

CLIの有無と登録状態は独立で、CLI実行やフックの発火・資格の確認は行わない。User JSON以外のproject/managed/inline config、信頼や個別pane PATHまでの実効性は回答しない。正式な設定形式は現在手順と[Claude](https://code.claude.com/docs/en/hooks#command-hook-fields)・[Codex](https://learn.chatgpt.com/docs/hooks)・[Copilot](https://docs.github.com/en/copilot/reference/hooks-reference)の一次仕様をrootが照合した。公式仕様の全形式を解釈する汎用shell parserや設定移行は作らない。

## 実装アンカー

- A1 `crates/protocol/src/{lib,agent_report}.rs` のReportedEngineとcurrent JSON規則、`crates/management-client/src/lib.rs::Method`、`crates/sodactl/src/{client,ws_client,main}.rs` と既存graphの表/JSON入口。新しいstatus DTO/readonly method/CLIを同一workで結線する。
- A2 `crates/persist/src/file.rs::{BoundedFile,ReadPolicy}`、`operation.rs::OperationPool`、`crates/agent-usage/src/source.rs::open_record` の安全な有限readを再利用。`tasks/src/file.rs::{paths,resolve}` と公開`tasks::limits`のPATH予算/空・相対要素除外を参照する。既存tasks bool検出はmetadataエラーを欠落に落とすため、そのまま利用すると今回のunknown区別を失う。既存launchの意味を変更せず、最小の静的metadata確認で区別する。
- A3 `crates/server/src/runtime/{mod,ws,lifecycle}.rs` と `ws/{graph,conversation}.rs` の通常管理grant/期限/応答上限。paneに所属しないサーバー設定なので、通常WSの専用有限readへ載せ、bridge/ペイン認証/入力gate/PTYへ追加しない。HTTP agents namespaceの既存pane必須POST契約は変更しない。
- A4 `docs/agent-reports.md` の現行3種手順、`crates/sodactl/src/agent_hook.rs`、private `AgentHttpFixture`・実CLIのmock HTTP/WS・TLS証明書fixture、既存`./scripts/smoke`の固定pair入口を再利用。test用sourcesは明示し、process全体のHOME/PATHを書き換えるunit testや実環境のconfig照会はしない。

## 設計への申し送り

サーバー開始時に検索/ユーザー設定sourceを固定し、要求にパス/コマンドを受け取らない。限定OperationPool内で既存BoundedFile/read_stableとJSON予算を使い、通常grantをread前後確認する。読み取りしか行わず、新しい永続化・通知・監視・ownership protocolは不要。既存の能力・経路へ載せる仕様をdesignにまとめ、別architecture工程は設けない候補とする。2タスク（status/CLI、正式fixture/文書）で進める。

観測結果の語彙・厳密DTO・必要イベント/matcher/commandのmatrix・設定欠落/不明の扱い・予算はdesignで固定する。専用CAは既存TLS接続を再利用する試験で結線を確認する。正式結合はcommitted外部WTから一回、途中は新規の判定と権限境界の限定試験に留める。
