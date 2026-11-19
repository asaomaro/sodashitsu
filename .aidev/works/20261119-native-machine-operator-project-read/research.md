# 調査 — Aの起動担当からBのファイルを読む

- 原版はAの起動した子に専用のMCPをつなぎ、元の引受値をBの `work.agent_tool` へ渡していた。Bの作業先を任意のAのパスとして扱わない。初回の縦断は、同じ担当からBのテキスト本文を読むところまで。 [原版の起動担当](/workspaces/sodashitsu/packages/server/src/work/WorkAgentLauncher.ts:130) [原版のツール契約](/workspaces/sodashitsu/packages/protocol/src/workAgent.ts:59)
- 現行RustでAの起動成功は通常ログイン、物理Pin、元依頼と引受値、Aの確定したworkspace/tab/pane/runを持つ。Claudeの追加入力は別の待機要件を持つため、テキスト読み取りにその待機条件を付けない。Codexの成功した起動も同じ権限の境界を使用できる。 [Aの起動](../../../crates/server/src/runtime/operator_requests/machine.rs) [Bへの起動結果](../20261119-native-machine-operator-result/design.md)
- Bの専用機械経路は `Role::TerminalClient` の現行Actorと引受値、元アプリ、期限、元の `ProjectInstance` を照合する。 `CheckPrompt` は現在のrunを照合し、最後の物理確認の前後で論理スコープを再確認する。読み取りの先では同じ存在・物理確認に追加指示の状態を要求する必要がない。 [Bの専用経路](../../../crates/server/src/runtime/tasks/operator/machine.rs) [橋の入口](../../../crates/server/src/runtime/bridge/dispatch/operator.rs)
- Bの固定プロジェクトの本文には、元の安定ハンドルとinodeを検査して同じFDから読む `workspace_files::read_scoped_bounded` を利用できる。読み始めと結果を返す前の元の論理スコープ、ファイルの本文上限、プロジェクト上位の否定条件が必要。既存の一覧と検索は `ProjectSpec` を受けて再オープンするので、同じ物理プロジェクトを維持する検証を個別に扱う。 [読み取りの実装](../../../crates/workspace-files/src/fs.rs)
- 通常ブリッジは汎用の `/api/v1/files/read` を許可するが、Aで起動した担当のrunにBの依頼を自動で固定することはしない。公開ルートに新しい引受経由の操作を加える必要はない。 [通常ブリッジの経路](../../../crates/server/src/runtime/bridge/dispatch.rs) [通常ファイルAPI](../../../crates/server/src/runtime/http/files.rs)
- Aの既存の端末内CLIは抽象UNIXソケットと起動時のpane/run/capabilityを持つ。通常の呼出行は1024バイトで、戻り値は `ask` のように専用の受付とその後の有界通信を分けられる。新しいCLIにはBの引受値やAの通常ログインを渡さない。 [実行内の契約](../../../crates/protocol/src/pane_invocation.rs) [モード設定](../../../docs/agent-reports.md)
- 検証は、独立した実A・BをOpenSSHでつなぎ、Aの実PTYからCLIを実行する。両PCに異なる本文を用意し、移動を照合する。元のBの物理プロジェクトやAの実行が失効すると、本文を返さない。元の作業と同一ソースをローカル作業ツリーで検証し、稼働中の担当のPCや状態を変えない。
