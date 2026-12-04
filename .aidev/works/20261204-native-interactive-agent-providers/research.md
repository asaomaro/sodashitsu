# 調査 — Linuxローカルの担当起動と前面観測

変更前のRust版は `31b77512`、比較に使う固定TypeScript版は `176b2025`。比較結果と実配布形態の根拠は主担当の一次照合 P1〜P18 に置く。 [要件](requirements.md) [主担当の一次照合](primary-notes.md)

## 調査の問い

- Q1 — 現在の起動入口は固定の種別・実行名をどこで選び、どの起動・会話機能と型を共有しているか。（AC1、AC2、AC4、AC7）
- Q2 — Linuxの前面プロセスを根拠に種別を識別できる条件と、端末画面から状態を判別できる条件は何か。（AC3、AC5）
- Q3 — 追加種別を観測応答、名前参照、グラフ、Web・TUIの既存表示へ通すには、どこで型や上限を確認する必要があるか。（AC4–AC7）
- Q4 — 既存UIの操作と再利用できる検証はどこまでか。固定参照のWeb起動操作はどの親項目に属するか。（AC6、AC7、AC-I1–AC-I5）

## 判明した事実

### 起動の入口と出力（Q1）

- F1 — 固定TSの専用起動は23種から選ぶ。実行名は `cursor` が `cursor-agent`、`kiro` が `kiro-cli`、残りは種別と同じ。TSも許可表、引数・行長、名前、前面シェル、同じ対象を照合する。Rustの通常CLIは現時点でClaude CodeとCodexを受理し、処理結果を `interrupt`、`command`、`readiness` と、名前付きの場合の `initial_name` に分けて返す。実端末の書き込みを始めた後の失敗や応答喪失でも、確認済みの段を返せる。 [P1–P3](primary-notes.md) [CLIの契約](../../../docs/agent-observation.md#空いている端末で担当を起動する)
- F2 — TUIの通常グラフに「ペイン追加」があり、候補を取る `graph_pane_options` と、作成・直接起動・監督線の段階結果を持つ追加操作を使う。候補は作業場所で解決できるClaude CodeとCodexの最大2種。グラフの起動結果は新規ペインでのOS起動段階を表す。入力待ちは通常の担当観測で確認する。 [P6・P10](primary-notes.md) [既存グラフの段階と結果](../20261203-native-tui-agent-graph/design.md#共有設定と既存タブへのペイン追加)
- F3 — `tasks::Kind` の通常タスク能力は5種（Claude Code、Codex、Muse、Agy、Copilot）で、初期指示用引数と固定5枠の起動設定を扱う。対話起動は現状Claude/Codexを同型へ変換し、`InitialLaunch` に確定した実行ファイルと作業場所を保持し、起動前に再照合する。PATH候補は絶対ディレクトリからメタデータと正規化で調べる。候補確認時に `--help` などのプロセスを実行しない。 [P13](primary-notes.md) [現在の起動情報](../../../crates/tasks/src/file.rs) [通常タスクの種別](../../../crates/tasks/src/kind.rs)

### プロセスと画面の証拠（Q2）

- F4 — Rustの観測種別は現在8種。PTYの所有run、前面、実行像を照合する。Nodeの `RuntimeWrapper` は現在BobとCursorの固定パターンに対応し、読み取るコマンドラインは最大4096バイト。固定TSにはNode/Bun、シェル、Python等の第一script候補、Pi/Kimi/Qwen/Lettaの既知package末尾の根拠があり、eval/moduleを除外する。両者の収集範囲と前面・曖昧性の扱いは異なる。 [P4・P5・P7・P8](primary-notes.md) [Rustのwrapper](../../../crates/pty/src/linux/observation/wrapper.rs) [Linuxの採取上限](../../../crates/pty/src/linux/observation/proc.rs)
- F5 — 追加15種の固定manifestで明示の入力待ちルールがあるのはDevin、Cline、Kiro、Amp、Hermes、Qwen、Letta、Maki。Pi、Gemini、OpenCode、Kimi、Droid、Kilo、Qoder CLIには明示の入力待ちルールがない。追加分のregionとgateにはRust実装が解釈する種類を使っている。状態の文字列だけでは可視の根拠に足りず、Rustは明示的な可視フラグを見て、不一致を `Evidence::None` とする。TS evaluatorの不一致時の既定値は `idle` で、`visibleIdle` は偽。TS CLIは `idle` / `done` を準備完了とする一方、Rust CLIは同じ担当を `Observed` かつ `Idle` と確認した場合のみ成功する。 [P9・P11・P12](primary-notes.md) [Rustのルールコンパイルと評価](../../../crates/agent-observation/src/manifests.rs) [通常CLIの準備確認](../../../crates/sodactl/src/agent_start.rs:110)
- F6 — Qwenの `composer_idle` は `bottom_non_empty_lines(30)`。現在の `SCREEN_ROWS=24` は採取とルールの妥当性検査に使われるため、Qwenのmanifestはそのままでは全体のコンパイルに失敗する。採取には幅256列、8192セル、32KiBの上限もあり、観測のJSON応答には別に4KiBの上限がある。 [P15](primary-notes.md) [上限](../../../crates/agent-observation/src/limits.rs) [採取](../../../crates/agent-observation/src/screen.rs:16) [regionの上限検査](../../../crates/agent-observation/src/manifests.rs:209)
- F7 — 公式の実配布情報では、GeminiはNodeで `@google/gemini-cli` の `dist/index.js` を起動するので、識別にはパッケージの情報も要る。ClineはNode launcherからBunを同梱した `bin/.cline` またはplatform packageの `bin/cline` を起動する。開発用の `src/index.ts` は別の入口。Hermesの `hermes` は `hermes_cli.main:main` に対応するPython console entry。これらの情報はPTYで照合する実行形態を定める根拠になる。 [公式資料との照合 P17](primary-notes.md)
- F7の補足 — PiはNode起動後に `process.title` を変更する。既定値 `pi` を設定した短命Nodeプロセスでは、実行像がNodeのまま、`cmdline` の非空引数が `pi` 一つ、`comm` が `pi` になった。Hermesの公式コードでは、Pythonの任意依存があればtitleを書き換え、無ければ `comm` を変更する。両種のscriptを使う起動形態に加え、title変更後の採取を検討する根拠になる。 [公式資料と短命プロセスの実測 P18](primary-notes.md)

### 表示の境界と既存操作（Q3・Q4）

- F8 — Webの厳密な観測decoder、グラフの `NamedKind` とサーバーの投影は観測8種に閉じている。グラフの `agent` は会話報告3種、`named_agent` は観測に基づく種別・名前を持つ。通常の名前解決は固定したrun・agentの有効な前面観測を使う。TUIの起動候補はグラフペイン用の `Options` の種別・候補件数の検査を受ける。 [P10・P14](primary-notes.md) [Web観測decoder](../../../web/src/agent-observation.ts) [Webグラフdecoder](../../../web/src/agent-graph.ts) [グラフの型](../../../crates/protocol/src/graph.rs) [現在の名前解決](../../../crates/server/src/runtime/panes/agent_names.rs:187)
- F9 — 通常Webの［担当情報］は確認・更新する読み取り画面。通常TUIのグラフには追加先・種別・監督役を確認するフォームがあり、候補移動と最終確定を分け、確定前のEscで戻れる。これらの現在の導線が今回の相互作用の基準になる。固定TSの `GraphAddForm.vue` には新規ペインと任意の監督線を選ぶ別操作があり、Nativeの `LocalGraph.vue` には相当する追加フォームがない。この残件は親の `T13.03.other-controls` に対応する。 [既存のWeb観測](../../../docs/agent-observation.md) [既存のTUIグラフ](../../../docs/tui.md#エージェントの連携グラフ) [P6・P16](primary-notes.md) [親の台帳](../../../docs/migration/progress.json)

## 影響範囲

- CLIから所有シェルへの専用起動、通常TUIグラフの候補・直接起動、両経路の起動種別・実行名が関係する。前面観測・名前・一覧や画面取得・状態待機・既存Web/TUI表示へは、観測種別と既存の証拠を通す境界で波及する。 [F1–F8](#判明した事実)
- 会話報告の3種と通常タスクの5種はそれぞれ現行の機能契約を持つ。拡張・再開・分岐などの起動能力を数える際にこの23種の表と混ぜない。 [P3・P10・P13・P14](primary-notes.md)

## 実現性 / リスク

- 同じ固定リビジョンのmanifestを、既存の評価器とサードパーティ表記を使って取り込める見込み。Qwenの30行、現行の可視フラグ・ゲートの意味、全ファイルのコンパイルは検証が必要。現行の評価器はコンパイル失敗も証拠なしとして返すため、条件に一致する入力で評価結果を確認する。 [F5・F6](#プロセスと画面の証拠q2) [出典](../../../third_party/herdr/NOTICE) [ライセンス](../../../third_party/herdr/LICENSE)
- 固定表に実行名があることと、実行後の前面が正しく識別できることを個別に確認する。scriptが残る場合は採取範囲内の完全な引数と実行像を用いる。Pi・Hermesの書き換え形態には実ランタイムと一致する単一の既定titleと `comm` を用いる。titleは偽装でき、配布元の同定や認証に使う根拠にはならない。 [F4・F7と補足](#プロセスと画面の証拠q2)
- 固定fixtureはPTYの前面・出力・起動と観測の組み合わせを検証できる。外部エージェントの実配布版、独自表示、ログインやモデルの成立まで確認した証拠にはならない。 [隔離検証の範囲](../../../docs/agent-observation.md)

## 実装アンカー

| 起点 | 現在ある処理と流用できる検証 |
| --- | --- |
| A1 通常CLI起動 | `agent_start::Request` とCLIの `Options` / `readiness` / `named_readiness`。サーバーの `agent_start` とownerの `start_shell_input` が前面と二段の書き込みを扱う。 `agent_start_cli.rs` と `smoke_cli_agent_start.py::fixture` は引用・実シェルと段間の干渉、確定済み結果の保持を確認する起点。 [要求](../../../crates/protocol/src/agent_start.rs) [CLI](../../../crates/sodactl/src/agent_start.rs) [サーバー](../../../crates/server/src/runtime/panes/agent_start.rs) [PTYへの入力](../../../crates/server/src/runtime/panes/owner/agent_start.rs) [CLI試験](../../../crates/sodactl/tests/agent_start_cli.rs) [実PTY fixture](../../../scripts/smoke_cli_agent_start.py:54) |
| A2 前面・画面観測 | `process` / `detect`、PTYの `Process::names` / `wrapper::identify`、`Screen`、`manifests::detect` / `compile` / `evaluate`。現在の `identify(exe, prefix)` は `comm` 採取前に呼ばれる。`names` は全採取後に同一プロセスを照合する。既存のwrapper・manifest試験と実PTYスモークを使える。 [採取](../../../crates/pty/src/linux/observation/proc.rs) [種別検出と根拠](../../../crates/agent-observation/src/detect.rs) [wrapperテスト](../../../crates/pty/src/linux/observation/wrapper/tests.rs) [manifestテスト](../../../crates/agent-observation/src/manifests/tests.rs) [実PTY観測](../../../scripts/smoke_agent_observation_runtime.py) |
| A3 名前・通常表示 | `agent_name_resolve` / `agent_name_set`、CLIの `agent_monitor`、Web観測とグラフのdecoder。既存の `smoke_cli_agent_names.py` はA1のfixtureを再利用する。通常TUIのグラフ表示とWebの担当情報には既存の名前表示試験がある。 [名前](../../../crates/server/src/runtime/panes/agent_names.rs) [CLIの一覧・画面・待機](../../../crates/sodactl/src/agent_monitor.rs) [実CLI](../../../scripts/smoke_cli_agent_names.py) [実TTY](../../../scripts/smoke_terminal_agent_names.py) [Webの担当名](../../../web/tests/agent-names-ui.spec.ts) [Webの厳密検査](../../../web/tests/agent-observation.test.ts) |
| A4 グラフの起動 | TUIフォーム `options_command`、`graph_pane::Options` / `Kind`、サーバーの `graph_options`、`InitialLaunch::interactive`。 `engine_failure_and_continue` の実TTY fixtureには、作成後の起動失敗から同一ペインで再開する既存ケースがある。 [TUIフォーム](../../../crates/tui/src/view/tab/graph/forms.rs:328) [候補の型](../../../crates/protocol/src/graph_pane.rs:81) [候補の解決](../../../crates/server/src/runtime/operator_requests/graph.rs:765) [起動情報](../../../crates/tasks/src/file.rs) [実TTY試験](../../../scripts/smoke_terminal_agent_graph_state.py:66) |

## 実装時の注意

- CLIの二段の書き込み、初期名の束縛、準備状態、グラフの直接起動は、それぞれ別の結果を保持している。準備期限切れ後にも確認済みの書き込みや確定名は読み取れ、種別が分かった段階の名前確定は `idle` に依存しない。 [通常の書き込み・命名](../../../docs/agent-observation.md) [グラフの段階](../20261203-native-tui-agent-graph/design.md#共有設定と既存タブへのペイン追加)
- 検出用の材料は現行の名前・観測応答の公開範囲に含まれない。完全なargvや生画面を応答へ足さず、所有・鮮度・対象変更、失効した名前の扱いを既存契約に合わせる。 [観測と名前の境界](../../../docs/agent-observation.md)

## design への申し送り

- 対話起動の固定種別と観測・命名・グラフの表現をどう揃えるか決める。会話報告3種、通常タスク5種の能力境界、PATHと実行ファイル・作業場所の再照合、TUI候補検査の扱いを明示する。 [F1–F4・F8](#判明した事実)
- Qwenの30行条件を採取とルール双方で扱えるようにし、画面上限と公開応答サイズをそれぞれ確認する。固定ルールの取り込み差分と既存NOTICE/LICENSEを確認する。状態の根拠が無い場合の `unknown` と、`idle` を観測しないままCLI起動が期限を迎えた場合の `AgentReadinessTimeout` を検証へ結び付ける。 [F5・F6](#プロセスと画面の証拠q2)
- fixtureで確認する形態を、直接実行、根拠のあるscript付きwrapper、Pi・Hermesのtitle書き換え後に対応させる。titleは `comm` 採取の後、同一プロセスの実ランタイムと `comm`、既存の予算内でEOFまで確認した引数で判定する。実配布版ごとの画面・端末条件は未特定。観測できる条件を設計と利用手順で明示する。既存の実PTY・実TTY・配信Webの経路で今回の差分を確認し、別worktreeの正式結合へまとめる。 [P7–P8・P11–P12・P17–P18](primary-notes.md) [検証の方針](../../../AGENTS.md)
- Webは現在の観測・名前表示、TUIは既存のペイン追加とその相互作用を通す。固定TSにあるWebグラフのペイン追加と任意の監督線は、今回の基盤を利用する独立した操作として `T13.03.other-controls` に引き継ぐ。 [P16](primary-notes.md)
