# タスク — 担当エンジンへ固定プロジェクトMCPを登録する

- [ ] T1: 両エンジンで remote_work を提示できる入力スキーマを公開する。
  依存: なし
  AC: AC1, AC4
  対象: crates/sodactl/src/work_mcp/tool.rs と関連テスト。
  点検: runtimeの入力検証・結果形式、ツール説明と既存動作の整合。
  検証: ルートの固定された操作・行動とプロパティが公開され、正しい入力のみディスパッチする。CodexとClaudeの実ツール一覧を後続の結合試験で照合する。
- [ ] T2: 既存のrun環境を用いたCodex・Claudeの登録引数を生成する。
  依存: T1
  AC: AC1, AC2, AC3
  対象: crates/tasks/src/file.rs とそのテスト、必要時同ディレクトリの小モジュール。
  点検: 名前の一意性、TOMLとJSONの引用、四つの環境変数名だけが出ること、固定コマンド、初期指示の順序、通常起動。
  検証: Codexの -c TOML とClaudeの --mcp-config JSONから、空白・引用符・バックスラッシュ・日本語を含む同じ絶対パス、固定の work / mcp、四つの変数名だけの一覧または展開参照を復元する。非UTF-8・制御文字・${ を含むパスを拒否する。末尾の区切り -- 後の一引数で固定文・空行・元の本文を観測し、先頭が -- の本文も設定の追加引数にならないことを確認する。通常の起動にMCPを足さない。
- [ ] T3: Aの配布バイナリから専用の担当起動に同梱CLIを渡す。
  依存: T2
  AC: AC1, AC2, AC3
  対象: crates/server/src/bin/soda.rs、runtime/mod.rs、runtime/operator_requests、docs/operator-requests.md。
  点検: 同梱の選択、通常ペインとローカル起動、失敗の返し方、既存の元依頼・回線・run確認。
  検証: 同梱CLI不在・最終名のリンク・実行権限不足を個別に作り、PATHと作業ルートに実行可能な偽CLIがあっても、Bへ engine_unavailable を返し偽CLI・エンジンを開始しない。通常ペインは起動できる。同梱のある配布用サーバーでは専用の起動だけが登録する。
- [ ] T4: 両SDKの担当PTYと実SSH、実エンジンの独立した起動を検証する。
  依存: T3
  AC: AC1, AC2, AC3, AC4
  対象: scripts/smoke と既存の実OpenSSH治具、必要箇所の回帰試験。
  点検: 横断点検に含める。
  検証: Rust SDK・Node.js SDKとCodex・Claudeの4組の実PTYで、生成した登録名の同梱CLIから発見、Bの読み取り、固定先で一回の実行を確認する。SSH切断後も同じPTYが動作しており、同じ経路が型付きの失効を返しBに追加の副作用がない。旧来の固定名の偽MCPと分離し、起動の権限変更の引数を含まず、既存のClaudeペイン報告フックの試験を再実行する。隔離した実CodexのApp Server一覧は生成名のサーバー情報・remote_work を返し、実ClaudeのループバックAPI入力では mcp__<生成名>__remote_work を検出する。
