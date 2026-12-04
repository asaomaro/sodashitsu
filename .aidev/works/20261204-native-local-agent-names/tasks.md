# タスク · 現在の担当に名前を付けて操作する

## 方針と作業順序

現在名の管理と表示、起動の初期名とCLI参照、正式smokeと手順の3タスクで進める。下の `依存:` に従う。上流はSol medium、実装・試験準備・独立点検はTerra medium、一次照合・実行・工程記録・Gitはrootが担当する。T1の中では共通Copy名型とプロトコル形状を先に確定し、サーバー・CLI・表示は変更ファイルが重ならない範囲で分担できる。各タスクは対象検証と必要な点検の後にローカルコミットし、その都度作業ブランチへpushする。[仕様](design.md) [構造設計](architecture.md) [実装アンカー A1–A4](research.md#実装アンカー)

## 検証と点検

- 既存release targetを再利用し、`cargo fmt -- --check` と `cargo test --release --locked` で変更した型・client・owner経路を絞って確認する。protocolは `json` 有効時の契約試験と単独no-default-featuresの確認を行う。Web/TUIは変更したパーサーと名前表示・期限の試験を対象とする。共有経路の変更に対応する既存ケースだけを追加し、未変更のserver/TUI全体を再試験しない。負対照は実際の不具合修正に追加する回帰試験に適用する。新機能の全guardに対する一律の変異試験は対象外とする。
- T1・T2は権限・寿命・ロック順・メタデータと実際の結果を独立taskcheckで点検する。T3は入口・fixture・手順をcrossで照合する。隔離した実経路の全ケースは通常配布物を固定し、test工程でコミット済みの作業フォルダ外worktreeからの正式 `./scripts/aidev smoke` 一回にまとめる。
- 既存fixtureの私有HOME・tmp・state・loopbackと実UIDを使う。対象HEAD、固定配布物とfixtureの識別、コマンド・終了結果・ログ参照を記録する。freshな独立最終レビューで最終差分と受入証拠を点検し、修正した差分は再点検する。strictと移行台帳同期後に、PRを作らず履歴保持の `--no-ff` でmainに統合してpushする。[PJ規約](../../../AGENTS.md)

## タスク

- [x] T1: 現在の担当への命名・変更・解除と名前解決を結線し、通常観測と既存Web/TUIに同じ名前を表示する
      対象: `crates/protocol/src/lib.rs` と新規の名前プロトコル、`crates/agent-observation/src/model.rs::{Agent,Reply}`、`crates/protocol/src/graph.rs::{GraphScreen,Pane}`、`crates/management-client/src/lib.rs::Method`、`crates/server/src/runtime/agents/{binding,resources}.rs` の `Context::bind_held`、`Target::{needs_image,with_current}`、`Ticket`、同 `panes/agent_jobs.rs::State::agent_job`、`panes/owner/observation.rs::Observation::finish`、`panes/mod.rs::Hub::observe_agent`、`panes/work_binding.rs::BindingScope::publish_run`、`panes/hub.rs::graph_observation` と `panes/graph.rs::{Run,Observation}`、`sodactl/src/{main,agent_monitor,graph_reads/wire}.rs` と名前操作の追加入口、`web/src/{agent-observation,agent-graph}.ts` と `components/AgentObservation.vue`、`crates/tui/src/{connection/tab,view/tab}/graph.rs`。根拠 調査A1・A2・A4、一次照合P9–P11、構造設計「責務と型の境界」「採取と確定の順序」
      依存: なし
      AC: AC1, AC2, AC4

  - 初回の有界な実行像採取、ownerの採用と直接返信、同じ名前表での一意性と解除、通常認証の `rename` と名前解決を結線する。未命名の任意メタデータは省略する。名前がある場合のキー・値・対象の検証は厳密に保つ。旧UUIDや旧型を補うalias・fallbackは加えない。
  - 5秒の観測期限で名前を表示・解決できなくなった後、新操作の有効な同像確認で名前だけを回復し、旧UUIDで始めた操作は拒否する。別像・別run・停止・閉鎖の解放と、無変更の結果・不明な休眠名の占有を限定試験で確認する。
  - 通常観測とグラフの厳密な型をRust/Web/TUIでそろえる。最大64paneの名前付き投影、遅延応答の `fresh_for_ms`、期限切れでの省略、報告kindだけで名前を結合しないことをパーサー・表示試験で確認する。

- [x] T2: 起動前の初期名予約と確定結果、既存CLI操作の明示 `@NAME` 参照を結線する
      対象: `crates/protocol/src/agent_start.rs::{Request,Reply}` と `agent_keys.rs::Target`、`crates/management-client/src/lib.rs::Method`、`crates/server/src/runtime/ws.rs` の通常WS寿命と `ws/agent_keys.rs::{Pending,start,finish_start}`、`panes/agent_start.rs::{Reservation,Receipts,Hub::agent_start}`、`panes/owner/observation.rs::Observation::finish` とT1の名前表、`crates/sodactl/src/{agent_start,agent_monitor,agent_prompt,agent_keys,graph_reads}.rs`。根拠 調査A1–A3、一次照合P9–P11、構造設計「採取と確定の順序」
      依存: T1
      AC: AC1, AC2, AC3, AC4

  - 不可逆入力前に初期名を予約する。元WSの起動記録の寿命を入力pendingから分け、名前表の同じ短い保持区間でライブ名・予約消費・確定UUIDを一緒に公開する。既存の `read/wait/prompt/send-keys/rename` に `@NAME` を通し、解決した4UUIDを操作の終了まで保持する。
  - 起動競合時の無入力、別kindの解放、確定とWS drop/期限の両順序、確定後のライブ名保持を限定試験で確認する。受領証・状況応答の喪失時は `initial_name:unknown`、既知の `bound` と二段writeは後続失敗でも保持する。初期名の確定UUIDと準備UUIDの一致、`@NAME` の解決後の再割当て・交代による別対象への入力がないことも検証する。

- [x] T3: 既存の隔離fixtureを再利用する正式smoke入口と利用手順を揃える
      対象: `scripts/{smoke_cli_agent_start,smoke_agent_monitor_cli,smoke_cli_agent_keys}.py` と実PTY/CLIの既存fixture、`web/tests/{agent-observation.test.ts,agent-observation-ui.spec.ts}` の通常担当表示、`crates/tui/src/view/tab/graph.rs` のグラフ表示と既存の実TTY fixture、`scripts/smoke`、`.aidev/config.yml::smokeCommands`、`docs/agent-observation.md`。根拠 調査A4、仕様AC5、構造設計「選択理由とtasksへの申し送り」
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5

  - T2のAPI・ソース固定と独立点検通過後は、T2限定ビルド中に非重複のfixture・手順を準備できる。正式実行とT3コミットはT2検証・コミット後に行う。
  - 私有実server/PTY/CLIで名前の設定・解除・寿命、起動前の重複拒否、初期名と名前参照の操作を一巡する。既存Web/TUIの結果は利用者が見るブラウザDOMと端末表示で確認できる形にし、正式smokeの入口にまとめる。
  - 利用手順をCLIのhelpに揃え、名前の寿命、初期名の結果が不明な場合、観測期限と表示、今回の受入範囲を文書化する。正式実行と証跡はtest工程に渡す。
