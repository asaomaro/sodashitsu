# タスク · 通常CLIから現在の担当へ指示を送る

## 方針と作業順序

型付きWS・owner・CLIを一緒に結線し、正式smokeの入口と利用手順を次のタスクで揃える。下の `依存:` に従う。Terra mediumが実装と試験準備を担当し、rootが一次照合・実行・工程記録を担当する。タスクごとに対象検証と必要な点検を通し、ローカルコミットと作業ブランチへのpushを行う。[設計](design.md) [調査A1–A4](research.md#実装アンカー)

## 検証と点検

- T1は既存release targetで `cargo fmt -- --check` と `cargo test --release --locked` を使う。新規promptのprotocol・management client・CLI契約とserverの新経路、共有する既存 `agent_keys_tests` とprotected promptの実owner関連ケースのみを対象とする。送信の対象・権限・入力所有・失効を独立taskcheckで点検する。
- T2は正式入口・fixture・文書の整合をcrossで点検する。コミット済みの作業フォルダ外worktreeで、一回の正式 `./scripts/aidev smoke` に実経路の結合確認をまとめる。私有HOME・state・tmp・loopbackの空きポート、fixture発行の資格情報と実PTYを用い、所有の確認ではuser namespaceによるUID変更を避ける。
- 対象HEAD、固定配布物・fixtureの識別、実行コマンド・終了結果・ログ参照を記録する。freshな独立最終レビューは最終差分と受入証拠を対象とし、修正時は該当差分を再点検する。strictと台帳同期・比較を通し、履歴を保持してmainに統合・pushする。[PJ規約](../../../../AGENTS.md)

## タスク

- [x] T1: 型付き `agent_prompt` を通常WSと既存のprotected入力へ結線し、CLIの送信・任意待機と境界試験を実装する
      対象: `crates/protocol/src/{lib,agent_prompt,agent_keys}.rs`（`agent_prompt.rs` 追加、既存 `Target/Outcome` 再利用）、`crates/management-client/src/lib.rs::{Method,Socket::call_with_start}`、`crates/server/src/runtime/ws.rs::Method` と同 `ws/agent_keys.rs::{Pending,start}`、`panes/{mod,hub,agent_keys}.rs`、`panes/work_binding.rs::BindingScope`、`panes/owner.rs::{PromptAuthority,PromptVerification}`、`crates/sodactl/src/{main,agent_prompt,agent_keys,agent_monitor,graph_reads}.rs`（`agent_prompt.rs` 追加）。参照 `panes/desktop_conversation.rs::State::desktop_prompt`。根拠 調査A1–A4
      依存: なし
      AC: AC1, AC2, AC3, AC4

  - 4UUID・本文制限・通常認証を確認してLocal権限で一度送る。実ownerによる現在の空composer・貼り付けモード・前面確認、本文とEnterの分割、停止・失効時の既存gate、厳密な受領証を使う。
  - CLIは全書込・部分・未書込・不明を区別し、全書込応答後の活動を同一run/agentで観測してから任意の到達条件を判定する。接続からの期限を共有し、待機が失敗しても書き込み結果を保持する。
  - 追加の限定試験で上限・不正入力、4UUIDとexpected bytes、本文の制御文字・貼り付け条件、変更・手入力・失効時の書き込み結果、無再送、初回idle・活動後到達・期限と送信済み結果を確認する。共有部は `runtime/ws/graph/tests/agent_keys_tests.rs` と `runtime/panes/prompt_input/scheduled_tests.rs` の現在画面・前面に関する既存ケースを選ぶ。

- [x] T2: 既存PTY fixtureを利用する正式smokeと通常CLIの利用手順を揃える
      対象: `scripts/smoke_cli_agent_prompt.py`（追加）、再利用 `scripts/{smoke_cli_agent_keys,smoke_agent_monitor_cli}.py` の私有PTY・認証・実CLI起動、`scripts/smoke` と `.aidev/config.yml::smokeCommands` の固定配布物向け入口、`docs/agent-observation.md`。根拠 調査A2–A4、設計のAC5
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5

  - 実CLIの通常送信と任意待機を一巡させ、受け取った本文とEnterの回数、送信後の活動と状態、run変更後の待機エラーと保持された送信結果を確認できるケースを登録する。test工程でrootが固定配布物の正式smokeを実行する。
  - 利用手順をhelpと揃え、本文と貼り付け条件、送信結果と任意待機のJSON・終了コード、全書込後に活動を取り逃した場合の扱いを記す。


- [x] T3: Local指示送信のwrite callbackと手入力のロック順を修正し、修正前に失敗する競合回帰を確認する
      対象: `crates/server/src/runtime/panes/owner.rs::PromptAuthority::Local::with_current` と同 `tests`、`scripts/smoke_cli_agent_prompt.py` の観測干渉の除去と失敗診断、根拠 `pty/src/linux/io.rs::write_ready` / `Pty::try_write_revoking` / `owner.rs::Control::Input`
      依存: T1, T2
      AC: AC2, AC4, AC5

  - 新Localだけのmanual mutex取得を除き、既存InputGateで実書込と手入力を順序づけたままatomic世代を照合する。InputGate内からmanual gateを待たないことと、世代変更を拒否することを実際のproduction authorityに対する有界回帰で確認する。
  - rootがpositive限定試験と配布buildを通して配布/test binaryを保存し、このLocal修正だけを元に戻したnegativeで当該回帰が失敗することを確認する。source bytes/modeを復元して同じ保存positive binaryを再実行する。テストが待ち続けず、失敗時も所有fixtureを回収する設計を必須とする。
  - 独立taskcheckと修正差分のcross/fresh final、同じ正式smokeの影響範囲を修正候補の外部committed worktreeで一回確認する。既に不変更のprotocol/client/CLI/他owner経路の全体を再実行しない。T3をlocal commit/pushし、strict後に修正branchをmainへ履歴保持merge/pushする。
