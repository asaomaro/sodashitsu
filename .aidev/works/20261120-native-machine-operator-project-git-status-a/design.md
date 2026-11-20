# 設計案 — 担当ペインのGit状態取得

- `sodactl work git status` は引数や標準入力を取らない。Aの実行内ソケットで `operator_project_git_status` を選び、起動確定とcapabilityの照合後に固定の追加行 `{"version":1}` を送る。依頼、実行、固定PJの資格情報はAが補う。
- 既存のファイル操作と同じAのAccessと2枠を使い、同じ元ログイン、SSH接続、runの送信ゲートを付ける。Bの端末専用のGit状態の固定経路へ型付き要求を一件送る。Aが採番した照会IDを含め、Bの結果を相関付ける。
- Bの変更状態を `{"status":"changes","files":[...]}` または `{"status":"not_repository","files":[]}` として返す。正常なリポジトリで変更がなければ `changes` と空配列。任意ディレクトリは指定できない。状態と相対パスはBと同じ閉じた値型を使う。
- ヘッダ・追加行・応答に個別の上限を使用し、状態応答にだけ最大3 MiB＋改行の予算を与える。Aの最大8秒、短い初期受付、実チャネルまでの枠保持は既存のファイル観測に合わせる。
- 通常ペインや別run、未確定の起動、失効時は既存のペインソケットの規則を適用する。Bが返す弾きに加えて、A側で保存済みの元の資格を再検査する。CLIは既存の一件のJSONと終了コードを使う。

## 受け入れ

- AC1 状態、変更一覧、変更なし、リポジトリなしの厳密な文書とCLIを確認する。
- AC2 現行の担当だけを認証し、余分な入力、通常と別ペイン、Bの元アプリと接続の失効を拒否する。
- AC3 固定要求、閉じた応答と相関、元の物理接続・同時2枠・期限と回収を確認する。
- AC4 実Rust/Node.js依頼、実A/B、OpenSSHとPTYで、AとBのGitの違い、Bの元PJ外、停止と回線失効を確認する。

## 依拠する既存の事実

- Aの現在のペイン認証と2枠、runの送信ゲート・既定期限・回線回収。 [ペイン内ソケット](../../../crates/server/src/runtime/pane_invocation/project_read.rs) [固定作業先のAccess](../../../crates/server/src/runtime/operator_requests/project_read.rs) [AのRelay](../../../crates/server/src/runtime/machines/proxy.rs)
- Bの専用要求の相関、読み取り専用の変更状態、物理PJへの束縛。 [Bの設計](../20261119-native-machine-operator-project-git-status-b/design.md) [状態文書](../../../crates/tasks/src/machine_operator/project_git_status.rs) [状態値](../../../crates/workspace-files/src/git_worktree.rs)
- 既存CLIと実OpenSSHの試験。 [現在のCLI](../../../crates/sodactl/src/project_read.rs) [実A/Bの試験](../../../scripts/smoke_machine_operator_project_read.py)
