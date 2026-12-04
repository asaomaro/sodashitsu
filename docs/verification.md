

## 通常CLI・端末版の会話作業先とメモ

固定した配布用 `soda` / `sodactl` の絶対パスを使い、`./scripts/smoke --tui-local-work` で検証します。`SODA_TEST_FIXED_BIN_DIR` は両実行物のあるディレクトリ、`SODA_TEST_TUI_LOCAL_WORK_LOGDIR` は作成済みの空の絶対ディレクトリです。必要なら既存設備と同じ `SODA_TEST_GUI_PYTHON`、`SODA_TEST_PYTHONPATH`、`SODA_TEST_NODE` を明示してください。

通常CLIの状態・準備・確定・メモ・再起動、通常TUIの9群10シナリオ（両通常起動、応答喪失、実run交代、物理管理接続交代、狭幅とresize・分割貼付、別workspaceのPJ、未保存の保持と破棄、記録再照会後の未保存確認、保持した下書きと終了前確認）を実TTY/PTY・正規フック入力・実ファイルで確認します。資格情報とstateはfixture専用で、利用者の実Claude/Codexアカウントは使いません。

個別ケースは `python3 scripts/smoke_terminal_local_work.py /absolute/soda /absolute/sodactl /absolute/new-logdir basic|edges|run-loss|connection|narrow|cross-project|dirty-draft|dirty-detour|dirty-retired-quit`。ログ先は個別実行のたびに新しくし、端末のscreen JSON、入力バイト列、結果を残します。元PTYの受信とACKを伴う復帰・不明な保存の自動再送なし・旧下書きの権限失効を合格条件に含めます。
