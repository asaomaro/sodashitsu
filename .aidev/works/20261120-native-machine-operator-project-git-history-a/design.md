# 設計 — 担当ペインから接続先のGit履歴を確認する

- `sodactl work git history` は引数を取らず、標準入力も読まない。標準出力にBの `status`、`commits`、`truncated` を持つ一件のJSONを書く。コミットの完全なID・親ID・件名・参照の装飾を保持する。上限は150件で、Bの固定範囲に151件目がある場合の打ち切り表示をそのまま返す。空の履歴は `history` と空配列、Gitリポジトリなしは `not_repository` と空配列。CLIの引数は終了コード2、資格・通信・応答・期限のエラーは終了コード1とする。
- Aのペインヘッダは `operator_project_git_history` を使用する。起動確定を待ち、現在のペインとrunを認証してから、バージョンだけの一行を受付ける。要求は改行込み4 KiB、応答本文は3 MiBに改行一つ。応答の履歴はBの型と同じ検証を行う。
- Aは専用のB照会を発行し、Bの元workspace、依頼、起動run、新規の照会IDを照合する。保持ログイン、固定先、実行の有効性を照会前後とローカル送信中に検査する。交換全体の8秒、要求受信の2秒、現行担当の有効期限を適用する。
- 既存のGit状態やファイル操作と同じ二件枠を使う。期限、元資格の失効、ローカル切断の後もRelayがOpenSSHチャネルを物理回収するまで枠を保持する。 [既存の認証と枠](../20261120-native-machine-operator-project-git-status-a/design.md)

## 受け入れ

- AC1 閉じた要求、コミットの完全なID・親ID・件名・装飾と打ち切り表示の保持、空の履歴、リポジトリなしを一件のJSONで検証する。
- AC2 実担当の確定、作業ディレクトリ、引数と通常ペイン、各失効を試験する。
- AC3 正常なBとの相関と不正応答、処理枠と物理回収を確認する。
- AC4 実OpenSSH、両SDKから起動した実PTYと同梱CLIで、CLIの `status`・`commits`・`truncated` をBの通常Gitの同じ範囲と照合する。Aのローカルコミットと、Bの隣接コミットの除外、担当停止後と回線切断後の拒否を確認する。

## 依拠する既存の事実

- AのGit状態は引数を取らず、元の依頼と保持ログインを使用する。送信したチャネルが物理回収されるまで枠を持つ。 [AのGit状態](../20261120-native-machine-operator-project-git-status-a/design.md)
- Bの履歴は通常Gitの範囲と結果を共用し、閉じた型で元の照会と相関する。 [Bの履歴](../20261120-native-machine-operator-project-git-history-b/design.md)
- 既存のA/Bの試験で、両SDKで起動した実PTYと同梱CLIの結果を別ディレクトリから比較できる。 [実OpenSSHの試験](../../../scripts/smoke_machine_operator_project_read.py)
