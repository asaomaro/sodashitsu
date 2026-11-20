# 操作元Aからの接続先編集のレビューガイド

1. `sodactl` は相対パス、編集票、版、標準入力の本文を検証する。ペイン内の認証後に編集の本文を送り、応答の票・位置・版を照合する。 [CLI](../../../crates/sodactl/src/project_read.rs) [利用手順](../../../docs/operator-requests.md)
2. Aのペイン内ソケットは現行runの起動確定と保持ログインを確認する。編集の要求・応答は操作ごとの行上限を持ち、既存の読み取り・一覧・検索と処理枠を共有する。 [ペイン内ソケット](../../../crates/server/src/runtime/pane_invocation/project_read.rs) [文書と上限](../../../crates/workspace-files/src/pane_edit.rs)
3. AのRelayは物理DATA開始を基準に未送信と未確認を判定する。同じ依頼のチャネルでBへ一件送り、処理枠はチャネルの回収まで保持する。保存応答の明示拒否はそのまま返す。 [編集リレー](../../../crates/server/src/runtime/machines/proxy/operator.rs)
4. Bの保存受付後に応答を失った場合は同じ編集票の状態を照会できる。実OpenSSHと4つの担当ペインで、Aの同名ファイルを保ち、Bの最大512 KiB、版の競合、Bの物理差し替え、枠、停止を確認した。 [検証記録](test-result.md)
