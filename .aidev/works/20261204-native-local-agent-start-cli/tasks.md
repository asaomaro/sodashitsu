# タスク · 通常CLIで空き端末の担当を起動して確認する

## 方針と作業順序

プロトコルからCLIの準備確認までを一つの実装タスクにまとめ、正式smokeと利用手順を次のタスクで揃える。下の `依存:` に従う。上流はSol medium、実装・試験準備・独立点検はTerra medium、一次照合・実行・工程記録・Gitはrootが担当する。各タスクは対象検証と必要な点検の後にローカルコミットし、その都度作業ブランチへpushする。[仕様](design.md) [構造設計](architecture.md) [実装アンカー A1–A4](research.md)

## 検証と点検

- 既存release targetで `cargo fmt -- --check` と `cargo test --release --locked` を使う。新規protocolの `json` 有効時の契約試験と、単独の `cargo check --release --locked -p sodashitsu-protocol --no-default-features` を行う。management client・CLI・PTY・serverは変更機能と、影響を受ける通常keys・prompt・forkの既存ケースを選ぶ。新機能に一律の変異試験を課さず、実際の不具合修正に追加する回帰試験には負対照を確認する。
- T1は権限・予約寿命・lock順・手入力・実書き込みと受領結果を独立taskcheckで点検する。T2は入口・fixture・文書をcrossで照合する。rootが通常配布ビルドを固定し、全ケースの結合はコミット済み外部worktreeの正式 `./scripts/aidev smoke` で一度確認する。
- 対象HEAD、固定配布物とfixtureの識別、実行コマンド、終了結果とログ参照を記録する。freshな独立最終レビューは最終差分と受入証拠を点検し、修正時は影響した差分を再点検する。strictと移行台帳同期を通し、PRを作らず履歴保持の `--no-ff` でmainに統合してpushする。[PJ規約](../../../AGENTS.md)

## タスク

- [x] T1: 通常WSの型、既存PTYの二段入力、CLIの起動・準備確認を結線し、限定試験で契約と境界を確認する
      対象: `crates/protocol/src/{agent_start,lib,agent_keys}.rs`（`agent_start.rs` 新設、既存 `Outcome` 再利用）、`crates/management-client/src/lib.rs::{Method,Socket::call_with_start}`、`crates/server/src/runtime/ws.rs::Method`、同 `ws/agent_keys.rs::{Pending,start}`（既存の外側 `timeout_at` とStartの二段結果保持）、同 `panes/{mod,hub,agent_start,owner}.rs`（`agent_start.rs` にStart専用の段受付・確定結果を追加、既存 `Slot::revoke_prompt`・`PromptVerification::{start_fork_input,enqueue_manual}` を参照）、同 `panes/work_binding.rs::BindingScope::publish_run`、`crates/pty/src/lib.rs::InputGate` と同 `linux/observation.rs::ObservationProbe::{root_shell_directory,sample,output_sequence}`、`crates/sodactl/src/{main,agent_start,graph_reads,agent_keys,agent_monitor}.rs`（`agent_start.rs` 新設）。参照 `ws/agent_fork.rs::fork_command`、`crates/tasks/src/file.rs::InitialLaunch::{interactive,revalidate}`。根拠 調査A1–A4、構造設計「予約と同期」「段間と受領結果」
      依存: なし
      AC: AC1, AC2, AC3, AC4

  - 3UUID・engine・argvを通常認証で受け付け、既存のroot shell観測とエンジン解決で起動行を検証する。一予約の中で各段のgateを個別に公開し、Ctrl+C後の静穏・同じroot像・cwd・手入力世代を確認してから行消去・コマンド・Enterを送る。試行gateの同期処理を使って取消と実書き込みを順序付ける。
  - Start専用の段受付・確定結果をWSの外側の期限処理からも参照できるようにする。外側の期限で試行を失効させても、第一段の既知結果は保持し、確実な未受付は未書込、受付後に確証のない段は不明として応答する。第一段全書込後に第二段準備または受領回収が期限を越えるケースを限定試験で確認する。
  - 限定試験で引用・上限・認証・対象相関、手入力や失効による取消、第一段だけ全書込で第二段未書込、部分と不明を確認する。CLI側の受領証fixtureで全体期限、同runかつ最初の指定エンジンの入力待ち、別エンジン・交代・準備失敗時の書き込み結果保持を確認する。

- [ ] T2: 既存の私有PTY fixtureを再利用する正式smoke入口と利用手順を揃える
      対象: `scripts/smoke_cli_agent_start.py`（追加）、再利用 `scripts/{smoke_cli_agent_keys,smoke_agent_monitor_cli}.py` の私有server・認証・実PTY・実CLI起動、`scripts/smoke` と `.aidev/config.yml::smokeCommands`、`docs/agent-observation.md`。根拠 調査A2–A4、仕様AC5、構造設計「tasks への申し送り」
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5

  - 私有HOME・state・tmp・loopbackで実UIDを維持する。実shellでargvを記録するfixtureエンジンを動かし、引数、書き込み結果、準備確認、別job拒否、段間の変更または結果不明を観測できる入口を登録する。正式smokeをtest工程に渡す。
  - 利用手順をhelpと揃え、対応shellの行編集条件、二段の受領証、準備確認の意味、終了コードと未検証範囲を記す。
