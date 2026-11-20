# タスク — 担当MCPの固定Git情報

- [ ] T1: 四つのGit観測とB由来の拒否の公開を現在の認可に同期する。
  依存: なし
  AC: AC2, AC4
  対象: crates/server/src/runtime/pane_invocation/project_read.rs と実ソケットのテスト。
  点検: 保持ログイン・物理回線・run、部分送信と期限の優先順位、既存の応答変換。
  検証: 別々のケースで既知のBの正常応答とB由来拒否を事前に観測する。事前認可後の最初のソケット書き込み直前で止め、ログアウト後にローカルの stale_pane だけを返す。異なるケースで実ソケットへ先頭1バイトだけ書いた後に止め、失効後は残りも追加行も送らずEOFとなる。期限切れ・I/Oを失効と誤分類しない既存条件を保ち、ファイル・execの公開経路を再検証する。
- [ ] T2: 同梱MCPのGit入力・固定A/Bリレー・既存結果型を接続する。
  依存: T1
  AC: AC1, AC2, AC3
  対象: crates/sodactl/src/{project_read,work_mcp}、docs/operator-requests.md。
  点検: 共用の厳密な型と応答相関、最大出力、既存のfileとexec。
  検証: 四操作の正常入力、必須欠落、余分、null、絶対・親パスを試す。形式が正しい未知IDと履歴範囲外は commit_not_found を成功データとして扱う。引用符・バックスラッシュ・改行を含む上限近い差分を既存応答型でエンコード・デコードし、そのパッチを上限内一件のMCP応答に包む。履歴の truncated も維持する。
- [ ] T3: 両SDKの実PTY・実SSHで固定Gitと拒否を検証する。
  依存: T2
  AC: AC1, AC2, AC3, AC4
  対象: scripts/smoke、scripts/smoke_machine_operator_project_read.py と scripts/smoke_machine_operator_project_exec_mcp.py、server の実ペイン公開競合試験。
  点検: 全体の横断点検に含める。
  検証: RustとNode.jsの実PTYのMCPをBの通常Gitと既存CLIの四結果に照合する。Aのルートと実cwdの別Gitを除外する。Bの固定外の作業ツリー変更・未追跡と、固定内外を変更する同一コミットを用意し、範囲外の情報を除く。通常ペイン・物理切断後も動作する同一PTYから、元RPC IDのデータなし拒否を確認する。正常・B由来の拒否・部分応答の失効を別々の実stdioで観測する。既存file、開始・照会・停止、stdio通知と実行の副作用一回も再検証する。
