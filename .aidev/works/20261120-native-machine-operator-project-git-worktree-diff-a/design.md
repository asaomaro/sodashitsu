# 設計案 — 担当ペインから接続先の未コミット差分を確認する

- `sodactl work git diff` は未ステージ、`--staged` はステージを比較する。`--path FILE` は元PJからの相対ファイル名一件。どちらも省略可能で、追加の引数、重複、標準入力をパラメータとして受け付けない。
- Aのペインヘッダは `operator_project_git_worktree_diff` を使う。起動確定を待ってcapabilityとrunを照合してから、`version`、`mode`、`path` の閉じたリクエスト一行を送る。相対ファイル名は最大4096バイト。追加行のJSONは16 KiBまでで、末尾の改行は別に数える。
- Aの固定先・保持ログイン・現行run、SSHのRelayと二件枠をGit状態と共用する。Aが新しい照会IDを付け、Bからの元識別子・照会・モード・ファイル名が一致することを確認する。
- Bの未コミット差分だけを取得する。標準出力は `mode`、`path`、`status`、`patch` が入るJSON一件。指定ファイルのみの未ステージの未追跡は `untracked`。通常の差分は `diff`、Gitリポジトリがないプロジェクトは `not_repository`。変更がない場合は `diff` と空文字の `patch` を返す。応答の3 MiBと改行一つを上限とする。
- ペインとRelayではGit状態と同じ8秒の交換期限を使う。追加行は交換期限までの残りと受付後2秒の短い方で受信する。Relayは確定済みの資格の失効時刻も期限に反映する。CLIが応答待ちを終えてもRelayが共有枠をSSHチャネルの物理回収まで保持する。B側では既存の差分処理がGit子の回収まで対応する枠を保持する。
- 送信前とBの応答受信後に現行run・保持ログイン・固定先を確認する。ローカル応答の作成後も同じ資格を再照合し、ソケットへの書き込み中に失効した場合は以降の送信を止める。 [ペインの期限と応答送信](../../../crates/server/src/runtime/pane_invocation/project_read.rs) [資格の再照合](../../../crates/server/src/runtime/operator_requests/project_read.rs) [Relayの処理枠](../../../crates/server/src/runtime/machines/proxy.rs)
- CLIの引数エラーは終了コード2とし、資格・通信・応答や期限を終了コード1で返す。既存の状態取得・ファイル操作の応答と枠を維持する。

## 受け入れ

- AC1 ステージ・未ステージ・空・未追跡・リポジトリなしと一件のJSONを検証する。
- AC2 実run、固定先、元の資格と期限を確認し、通常ペインやパス・引数の拒否を検証する。
- AC3 閉じた要求・応答、Bの完全な相関、同時枠、実チャネルの回収と既存の操作を確認する。
- AC4 実OpenSSH、RustとNode.jsの元依頼、実A/B・PTY・同梱CLIで、異なるA/Bの変更とBの元PJ外を確認する。現行の担当が停止した後と回線を切断した後に拒否することも検証する。

## 依拠する既存の事実

- 既存のペイン認証、保持ログイン、相関、枠とチャネル失効。 [AのGit状態設計](../20261120-native-machine-operator-project-git-status-a/design.md) [ローカルペインヘッダ](../../../crates/protocol/src/pane_invocation.rs)
- Bの固定プロジェクトの既存Gitの差分と閉じた結果。 [Bの設計](../20261120-native-machine-operator-project-git-worktree-diff-b/design.md) [差分の型](../../../crates/workspace-files/src/git_worktree.rs)
- CLIと実OpenSSHの既存fixture。 [同梱CLI](../../../crates/sodactl/src/project_read.rs) [A/B実結合](../../../scripts/smoke_machine_operator_project_read.py)

## オプションと同じ名前のファイル

先頭が `-` の相対パスには `--path=FILE` を使う。空白で区切った `--path` の直後にオプションと解釈できる文字列を置くと、終了コード2を返す。通常の `--path FILE` と `--path=FILE` のいずれも重複指定を拒否する。
