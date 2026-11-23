# タスク · 通常sodactlからローカルの構成と履歴を読む

- [x] T1。既存management-clientに現在の三つの読取りを追加し、同じ通常WebSocketの確定応答、送受信サイズとJSON全域、一回の読取り、途中切断・不正応答の扱いを確認する。独立点検対象。
      対象 `crates/management-client/src/lib.rs` と既存試験。[現在のAPI](research.md#a2-現在のrust-apiと資格)。試験は `cargo test --locked -p sodashitsu-management-client`。
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2。配布sodactlのshow・history、既存認証、構成と線の照合、部分IDと完全ID、上限と履歴の検査、読みやすい安全な表とJSONを実装する。型・UUID・重複・付加フィールド・履歴の順序、範囲、空、不正引数、終了と出力をユニット試験で確かめる。独立点検対象。
      対象 `crates/sodactl/src/{main,graph_reads}.rs` と `graph_reads/` のワイヤー型と試験。[CLIの固定版](research.md#a1-固定typescript)。試験は `cargo test --locked -p sodactl`。
      依存: T1
      AC: AC1, AC2, AC3
- [ ] T3。固定実sodaと実sodactl、管理WSと実PTYを使う隔離検証を作る。二つの端点と停止端末、本文とEnterの受信後の履歴、フィルター、表とJSON、削除・ログアウト、空と不正を確認する。実CLIで有効な先頭部分の一意一致・不一致・曖昧を調べ、成功時の履歴と失敗時のエラー名を照合する。固定応答で設定取得後の切断、構成にない端点、違うIDの履歴を作り、途中切断・失効済みセッション・不正応答の終了コード、標準エラーの種別、標準出力が空であることを照合する。上限は実CLIで 1 と 6400 の受理および送信値と、0 と 6401 の入力エラーを確かめる。手順を利用者文書に記載する。
      対象 `scripts/smoke_cli_graph_reads.py`、`scripts/native_ws.py` の利用、`docs/sodactl.md`。[実機経路](research.md#a3-検証)。試験は `python3 scripts/smoke_cli_graph_reads.py <固定soda絶対パス> <固定sodactl絶対パス>` と外部作業ツリーの `aidev smoke`。
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
