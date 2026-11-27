# タスク · LinuxでCodexの会話を同じ場所へ分岐する

- [x] T1。現在の会話と作業場所の照合、子シェルへの起動、種類別の準備監視を結線する。独立点検対象。
      AC: AC1, AC2, AC4
      対象: `ws/agent_fork`、認証されたフック、子シェルを作る `ForkSource`、PTYの物理場所、確認応答とRust/Vueの検査、通常管理WebSocketの試験
      検証: Codex報告と実前面、同じrun内の会話・物理プロセス・CWD交代、無効UUID、引用済み一引数と起動前の上限、開始接続と子run、誤ったエンジンの準備拒否を確認する。実PTYに届く固定引数の順を検査する。起動入力の全量受理で分岐元を記録し、未受理・部分・結果不明では記録しない。Codexのworktreeの直接要求は子とGitの変更0件。
- [x] T2。共有管理クライアントと配布CLI・Vue・Linux端末版を現行の同じ場所の確認応答につなぐ。独立点検対象。
      AC: AC3, AC4
      対象: `management-client/agent_fork`、`sodactl/agent_fork`、`web/src/agent-fork.ts` とVueダイアログ、`tui/view/tab/agent_fork.rs`
      依存: T1
      検証: 型の不正なエンジン値と古い応答を拒否する。実候補の種類を表示し、Codexからworktreeへ進めない。CLI・Vue・端末それぞれにCodexの同じ場所への分岐と通常の子への入力を用意し、Claude Codeの同じ場所とworktree、最初の知らせの既存操作を維持する。
- [x] T3。固定配布版を実PTY・実ブラウザで受け入れ、使用手順と証跡を残す。
      AC: AC1, AC2, AC3, AC4
      対象: 固定配布へのスモーク、通常管理・CLI、配布Vue・端末の回帰試験、利用手順
      依存: T2
      検証: 確定した子へのCodexの固定起動の引数と通常入力、引用符入りの作業場所、資格失効・子run交代・起動不明時の再送0回を実際の入口で観測する。全量を受理した起動だけをグラフに載せる。固定旧版の拒否と、配布CLI・Vue・端末の全てでCodexの同じ場所が通り、worktreeは拒否されることを観測する。全ての入口でClaude Codeの同じ場所とworktree、最初の知らせも確認する。
