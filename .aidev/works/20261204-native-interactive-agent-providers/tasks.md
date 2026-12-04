# タスク — Linuxローカルの担当起動と前面観測

## 実装方針

既存のCLIとTUIグラフで担当を選び、同じ担当を観測・命名し通常表示で確認できるところまでを、同じworkの3タスクで進める。上流はSol medium、実装・試験準備・独立点検はTerra medium。一次資料、試験実行、Git、工程記録とチェックはrootが担当する。 [要件](requirements.md) [仕様](design.md) [実装アンカー A1–A4](research.md#実装アンカー)

## 作業順序と依存関係

下の `依存:` に従う。T1の冒頭で対話種別・公開文字列・実行名・グラフ候補の契約を確定し、下流の担当に共有する。共通型への置換で既存のmatch・strict decoder・呼び出しがコンパイル不能になる場合は、同じT1で必要な結線まで行い、変更単位をビルド可能にする。`対象` が重なるソースは作業中のタスクだけが編集する。対象検証と該当する独立点検を通過したタスクをrootがコミットし、その都度作業ブランチへpushする。

## リスク / 留意点

- 種別を増やしても、会話報告3種、通常タスク5種、既存の再開・分岐・指示送信の許可は現在の契約に従う。CLIの入力受領、グラフのspawn結果、前面の種別、入力待ちの証拠は別々に検証する。 [D1–D4](decisions.md)
- Pi/Hermesのtitle判定は実ランタイム・完全な既定title・一致する `comm`・同予算内EOFの組に限定する。Qwenの30行は同じ画面の証拠として扱い、既存の24行、入力欄取得、列・セル・バイト上限を確認する。 [P15・P18](primary-notes.md) [D5](decisions.md)
- Webは観測・名前表示を更新する。Webグラフの新規ペイン追加・任意監督は、親台帳 `T13.03.other-controls` に属する独立の操作として扱う。 [D3](decisions.md)

## テスト方針

- codingでは既存release targetで `cargo fmt -- --check` と `cargo test --release --locked` を変更したcrate・経路へ絞る。Webはstrict decoder・表示の変更に対応する既存試験を使う。通常の変更では関連試験を一度とし、共有経路の変更・競合解消・退行がある場合に影響範囲を加える。負対照は回帰修正に適用し、今回の新機能は必要な異常系・権限・取消・結果不明を確認する。 [PJの検証方針](../../../AGENTS.md)
- test工程の正式結合は、コミット済みの作業フォルダ外worktreeで対象HEADの `soda`、`sodactl` と埋め込まれた配信Webを固定し、一回の入口へまとめる。私有HOME・state・tmp・PATH・loopback、実UID、実PTY/TTY、ブラウザDOMを用いる。固定の全23種は型・実行名と観測の限定試験で網羅し、利用経路の実結合では明示idle、kind識別後の準備期限切れ、初期名と `@NAME`、TUIの選択と起動、Web/TUIの表示を代表例で一巡する。T3では正式入口・fixture・手順を準備し、正式実行とACの判定はtest工程で記録する。 [試験アンカー](research.md#実装アンカー) [ブラウザで観測する項目](../../conventions/e2e-observe-browser.md)
- 記録は対象HEAD、固定配布物・fixtureの識別、コマンド、終了結果、ログ参照を残す。crossはタスク間の型・対象・入口・手順の整合を点検し、freshな独立最終レビューで最終差分・全AC・証拠を点検する。修正差分を再点検し、strictと移行台帳の同期を通してから、PRを作らず `--no-ff` でmainへ統合しpushする。 [PJの進め方](../../../AGENTS.md)

## タスク

- [x] T1: 固定対話種別を共有し、通常CLIとTUIグラフのRust起動経路へ通す
      対象: `crates/protocol/src/{lib,agent_kind,agent_start,graph,graph_pane}.rs`（`agent_kind.rs` を追加）、`crates/management-client/src/lib.rs::Method`、`crates/tasks/src/file.rs::{resolve,InitialLaunch}`、`crates/sodactl/src/agent_start.rs::{Options,readiness,named_readiness}`、`crates/server/src/runtime/ws/agent_keys.rs`、`crates/server/src/runtime/panes/{agent_start,agent_names,hub}.rs`、`crates/server/src/runtime/operator_requests/graph.rs::{graph_options,prepare}`、`crates/agent-observation/src/model.rs::Kind`、および共通型に追従する最小限の既存呼び出しとTUIフォームの型。根拠 [調査 A1・A3・A4](research.md#実装アンカー)。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC7

  - 壊れ得る操作 — 空シェルへの二段入力、初期名の予約・照会と現在担当固定、固定実行名のPATH再照合、選んだタブの候補とspawn、既存の報告・通常タスクの型・権限。CLI/APIの識別子と既存結果を揃え、TUIの候補リストが空・上限・重複・古い対象の場合を扱う。
  - 限定試験 — `protocol` の `agent_start` / `graph_pane` の型、23種の名前、CLI/JSON往復、候補不正を確認する。`tasks::file::linux::tests` のPATHと `InitialLaunch`、`sodactl/tests/agent_start_cli.rs`、serverの `panes/tests/agent_start_ws.rs` と `ws/graph/tests.rs` の該当ケースを使い、引用と段別の受領、予約、候補と直接起動を限定確認する。
  - 独立taskcheck — 型の許可集合、二段受領と名前予約、grant・run・前面の照合、固定実行名・作業場所とspawnの所有範囲。

- [x] T2: 所有前面の23種を識別し、根拠のある画面状態を既存観測へ返す
      対象: `crates/pty/src/{model,unsupported}.rs` と `crates/pty/src/linux/observation/{proc,wrapper}.rs`、`crates/agent-observation/src/{process,detect,screen,limits,manifests}.rs` と既存試験、`crates/server/src/runtime/panes/owner/observation.rs` の既存観測採取への接続、`third_party/herdr/agent-detection/` の固定追加15種と `NOTICE`、`LICENSE` の確認。根拠 [調査 A2](research.md#実装アンカー) [P12・P15・P17–P18](primary-notes.md)。
      依存: T1
      AC: AC3, AC4, AC5, AC6, AC7

  - 壊れ得る操作 — 既存8種の前面観測、Bob/Cursorのwrapper、古い・曖昧な前面の拒否、Claude/Codexの明示idleと入力欄証拠、名前が別担当へ移らないこと。追加kindは実行像と有界wrapper証拠から関連付け、可視条件のある状態だけを返す。
  - 限定試験 — PTYの `linux/observation/wrapper/tests.rs` と既存採取試験で直接・script付き・title書き換え後の証拠を確認する。別runtime、eval/module、未終端またはEOF未確認、後続非空、comm不一致と曖昧な前面を含める。 `agent-observation` の `manifests/tests.rs` と `detect/tests.rs` 等で固定追加15種の読込み、kindごとの証拠、未判定、Qwenの追加行と予算、既存24行・全可視行の回帰を確認する。
  - 独立taskcheck — 採取の所有・同一性・完全性、有限の証拠と公開境界、manifestの取込元と上限、種別・証拠・入力権限の関係。

- [ ] T3: 通常Web/TUIの利用操作、正式結合の入口と利用手順を揃える
      対象: `web/src/{agent-observation,agent-graph}.ts`、`web/src/components/AgentObservation.vue`、`web/tests/{agent-observation.test.ts,agent-names-ui.spec.ts}`、`web/dist` の配信物、`crates/tui/src/view/tab/graph.rs` と `graph/forms.rs`、`scripts/{smoke_cli_agent_start,smoke_cli_agent_names,smoke_agent_monitor_cli,smoke_terminal_agent_names,smoke_terminal_agent_graph_state}.py` の既存fixture、`scripts/smoke`、`.aidev/config.yml::smokeCommands` の正式入口、`docs/{agent-observation,tui,sodactl}.md` の担当操作。根拠 [調査 A1–A4](research.md#実装アンカー) [Web配信物](../../../docs/web.md#ビルドと試験)。
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5

  - 壊れ得る操作 — 通常Web/TUIでの種類・名前表示と期限切れ、TUIグラフの種類欄・別タブへの候補更新・確定前の取消・結果表示、画面を操作する入力のPTYからの分離。既存フォームに追加候補を載せ、画面ごとの開閉・選択・フォーカスを維持する。
  - 限定試験と正式準備 — Webの既存decoder・表示試験、TUIの該当フォーム試験を更新する。隔離PATHのfixtureを既存の実CLI・実TTY・配信DOM試験へ組み込み、書き込みと準備、命名、候補・起動・監督線、画面操作を同じ配布物で確認できる入口を揃える。資料ではkindの選び方、準備未確認の場合に残る結果、確認した形態を案内する。T3の完了条件は限定確認と正式入口の準備までとし、正式結合をtest工程へ渡す。
  - 独立点検 — 既存のフォーム・表示・fixture・手順のつなぎ目をcrossで点検する。実装で所有または端末入力経路を変える必要が生じた場合は、対象境界を明示し、コミット前にtaskcheckの要否を判定し直す。
