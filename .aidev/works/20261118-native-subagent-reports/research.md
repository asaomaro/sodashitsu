# 調査 — Claude Codeのサブエージェント

## 現行の挙動と資料

- Node側は `packages/server/src/agent/{SubagentTracker,AgentReportSocket,AgentIntegrationInstaller}.ts` と `docs/agent-graph.md` の「サブエージェントの表示の仕組みと制約」。1会話で最大256件を数え、一覧は64件まで。報告受理前と0件をCLIで区別する。実行予定の説明、入れ子、Stop時の照合、記録ファイルを別の実装で組み合わせている。現在の Rust へ旧IPCや保存形式を移さず、まず公式の開始・終了による事実を同じrunへ結線する。
- Claude Codeの公式 `SubagentStart` は `session_id` と `agent_id` と `agent_type` を標準入力へ送る。種類は基本の agent 名のほか、プラグイン由来の `plugin-name:agent-name` がある。再開時にも開始が届く。終了も同じ識別子を持つが、Claude内部のイベントから対応する開始が無い場合もある。終了時の記録パス、アシスタントの最終メッセージやバックグラウンド一覧は今回の報告へ使わない。フックのstdout/stderrを空にして正常終了させる。[公式の SubagentStart / SubagentStop](https://code.claude.com/docs/en/hooks#subagentstart)
- `SubagentStop` は長いメッセージや配列を含む可能性がある。エージェントのすべての出力に対する最低・最大値は公式資料に示されていない。今回の採用に必要な4項目は短く、Unix上の1KiBを維持できる。入力パイプだけは既存SessionStart/Endの32KiBを維持しつつ、ClaudeのSubagentStopへ有限の追加余裕を設ける。上限を超えた入力や報告が届かなかった場合、稼働の真の件数とは断定しない。
- Claude側の `Stop` はバックグラウンドタスク一覧を送れる。対応する親へ関連付ける処理は、通常の開始・終了とは別の条件を持ち、今回の観測上限には混ぜない。利用者の実モデルと実フック設定は起動していない。[公式の Stop](https://code.claude.com/docs/en/hooks#stop)

## Rustの実装アンカー

- `crates/protocol/src/agent_report.rs` と `pane_invocation.rs` に親会話とstrictな1KiBの型がある。`crates/sodactl/src/agent_hook.rs` は現行Linuxの非ブロッキングstdin、単一500ms、公式JSON投影を持つ。現行受付の経路を再利用する。
- `crates/server/src/runtime/panes/{hub,mod}.rs` で現在のSlotに会話報告を保持し、停⽌・退役・新しいrunで失効する。通常ログイン読み取りは専用4枠・期限2秒、ソケット報告は独立16枠。`runtime/http/agents.rs` は通常セッションの現在workspace/pane/runを結び、ブリッジからは報告を開示しない。同じ権限・枠で別の読み取りを提供できる。
- 読取で保持256件の全部を複写せず、最大64件の応答だけをHubから返す。稼働が続く同じ親会話の再報告では子の情報を保持し、親の切替や終了で解放する。新/旧の区別はOSのPIDでなく、Sodaのrunと親の報告識別子で検証する。
