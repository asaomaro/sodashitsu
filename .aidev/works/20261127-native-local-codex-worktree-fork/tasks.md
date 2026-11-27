# タスク · LinuxでCodexの会話を新しいworktreeへ分岐する

## 実装方針

[要件](requirements.md)と[設計](design.md)を一つのworkで扱う。先行のCodex同一ディレクトリ分岐のdeliver後に開始する。サーバーのGitとPTY、通知、利用者の入口を順に結線し、タスクごとに検証してローカルコミットする。通知の開始権限、報告の切替、確定結果不明の扱いを重点的に点検する。

## 作業順序と依存関係

下の `依存:` に従う。確定したGitの結果と起動入力が通知の入力になり、通知と起動の照会結果が各入口の入力になる。

## テスト方針

- 既存の登録スモークと配布Vue・端末の検証を伸ばす。固定したLinuxの配布物を作業フォルダ外で起動し、隔離した状態・ポート、実GitとPTY、実Chromiumを使用する。フックは実装と同じ経路で送信する。候補と実際に作成されたブランチ・cwd、公開結果と端末に届いた各入力を直接照合する。
- 固定旧Rust配布物のworktree拒否と、通知の新UUIDの条件だけ外した隔離ビルドで旧UUIDのケースが失敗することを確認する。試験の詳細はブラウザー観測と回帰の負の対照の規約に従う。 [ブラウザー観測](../../conventions/e2e-observe-browser.md) [負の対照](../../conventions/regression-negative-control.md)

## タスク

- [x] T1: Codexのworktree確認・Git checkout・子PTYへの起動を結線する。
      対象: `crates/server/src/runtime/ws/agent_fork.rs` の `Current::preview_id`、`preview_worktree`、`launch_worktree` と `launch_child`、`runtime/panes/fork_child.rs`、`runtime/panes/tests/agent_fork_ws.rs`。根拠 R1〜R3。
      依存: なし
      AC: AC1, AC2
      点検: 元の現行性とGitの確認、作成後の既知パスと結果不明、予約から物理起動までを独立点検する。実GitとPTYで固定引数、元状態の保持、競合と作成・起動回数を観測する。
- [x] T2: 子の新しい会話報告を、最初の知らせの一回配送に結びつける。
      対象: `runtime/ws/agent_fork/readiness.rs`、`runtime/agents/binding.rs` の `ForkReader`、`runtime/panes/work_binding.rs`、`runtime/pane_invocation.rs`、`runtime/panes/owner.rs` と `owner/observation.rs`、`crates/pty/src/linux/observation.rs`。根拠 R1、R4、R5。
      依存: T1
      AC: AC3
      点検: 報告と物理プロセスの一致、両書込み境界の寿命と権限、結果の一回確定を独立点検する。承認中、新UUIDの未受信・誤報告、書込み間の交代と部分受理を実PTYで確認する。本文とEnterのそれぞれで物理受領が不明になる条件を作り、`outcome_unknown` が確定し、再照会・再接続後の追加書込みが0回であることを実PTYで確認する。
- [ ] T3: 既存のCLI・Vue・端末版にCodexのworktree選択と結果を結線する。
      対象: `crates/management-client/src/agent_fork/worktree.rs`、`crates/sodactl/src/agent_fork/flow.rs`、`web/src/components/WorkspaceSession.vue`、`web/src/components/AgentForkDialog.vue`、`crates/tui/src/view/tab/agent_fork.rs` と `agent_fork/worktree.rs`。根拠 R2、R5。
      依存: T1, T2
      AC: AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 確認ID、開始接続、子run、フォーカスと通知の追跡を独立点検する。既存の通常入口と通知の初期オフを維持する。
- [ ] T4: 配布版の実入口の検証と利用手順を登録する。
      対象: `scripts/smoke`、`scripts/smoke_agent_fork_codex.py`、`scripts/smoke_terminal_agent_fork.py`、`web/tests/agent-fork.spec.ts`、`docs/server-runtime.md`、`docs/tui.md`。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 実配布のスモークを登録し、codingで実行可能な状態にする。testでは固定候補でCodexの同じ場所、Claude Codeの同じ場所とworktree、Claude Codeのworktreeで選択した最初の知らせをそれぞれ回帰検証する。固定候補の証跡と対照条件を残し、workの横断点検と独立最終レビューに渡す。
