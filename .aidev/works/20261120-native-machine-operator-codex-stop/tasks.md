# タスク · Codexの公式Stopを使った追加入力

- [x] T1: 公式CodexのUserPromptSubmitとStopを現在の会話・turnに束縛する。
  対象: crates/{protocol/src/agent_report.rs,sodactl/src/agent_hook.rs}。
  依存: なし
  AC: AC1, AC2, AC3
  点検: 生の通知本文の除外、他のエンジンに閉じた振り分け、turnの状態、重複、フック入力上限を独立点検する。
  検証: 公式Stop形式の正常・無効・継続、最終回答付きStopの入力上限ちょうどと上限+1、他のフックの従来上限、会話ID・turn ID・状態だけが通知として出力されること、別会話・別turn、重複Stop・重複送信報告、次の正しいturnを検証する。候補を消費した後、新しいturnに進んでから旧提出と旧停止を再着信させても再発行されず、256件の上限ではその会話の追加入力を終了すること、Codexが直接使える15秒窓を得ないこと、Claude Codeの待機処理が維持されることを確認する。
- [x] T2: 操作元がCodexにも追加入力を登録し、現在の担当と空欄を照合して送る。
  対象: crates/server/src/runtime/{operator_requests/machine.rs,operator_requests/machine/followup.rs,panes}。
  依存: T1
  AC: AC1, AC2, AC3
  点検: 既存物理境界・有界な観測・保持認可を経由して初回と追加のrunを束縛することを独立点検する。
  検証: 通常経路で物理二枠を占有して遅延観測を退け、保持観測の最終利用時刻と期限を比較する。実サーバ入口でCodex Stopを登録し、通知直後でも現行runの空欄観測を経ること、別会話・権限画面・未送信の下書きが候補を操作へ進めないことを確かめる。現在の入力欄・前面・会話・保持認可と物理PTYを使い、本文前の失効はゼロバイトで未送信、本文後の失効はEnterなしで同じIDの結果不明になることを再検証する。
- [ ] T3: 実Codexの追加入力を両SDKで受け入れ、公式フック設定を案内する。
  対象: scripts/{smoke,smoke_machine_operator_real_input.py}、docs/{agent-reports,operator-requests}.md、親タスク台帳。
  依存: T2
  AC: AC1, AC2, AC3
  検証: Linuxの隔離配布ビルド、実OpenSSHと実PTY、各runの専用HOMEとループバックモデル、通常のCPU割当を使う。初回応答表示と一致する公式Stopの後、期限内にBで登録し、Bの原文、Aの保存、実モデル最新入力一回、Bの同じIDのsentを照合する。同じファイルの再受付は同じID・sentで、入力は増えない。製品文書が案内するCodexの信頼済み設定でStopが動き、そのコマンドが空のJSONを返すこと、実Codexの版を記録する。旧版の両SDKの失敗とClaude Codeの短時間・長時間経路を再確認する。
