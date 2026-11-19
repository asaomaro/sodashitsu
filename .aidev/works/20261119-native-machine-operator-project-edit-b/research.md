# 調査 — 接続先の担当依頼からファイルを編集する

## 既存の事実

- 操作元Aで起動した担当と接続先Bの元の依頼は、`Record::check_claim` と `check_launched_run` で照合できる。元アプリとPJ、稼働世代は `operator_project_check` と `with_target` に既存の検査がある。固定の物理PJは `ProjectCheck::project` の安定ハンドルを使用する。 [Bの資格と依頼](../../../crates/server/src/runtime/tasks/operator/machine.rs) [物理PJの検査とI/O](../../../crates/server/src/runtime/tasks/operator.rs)
- Bのファイル検索・読み取り・一覧は同じ `project_file_access` と `operator_io_for` の枠2件を使う。現在のreadonly待機は実操作が終わるまで枠を保持する一方、コミット中の終了を `Unavailable` にまとめる。保存結果には実効果を残すため、コミットを追跡する既存の `Cancellation` と `Settlement` を使う。 [Bのファイル操作](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs) [操作の監視](../../../crates/persist/src/operation.rs)
- 固定保存には `ScopedReadTicket` が必要。ファイルのmetadata、内容の版、根の安定ハンドルとstatがそろう。内容の版はSHA-256で、同じ内容の別ファイルでも同じ値になる。通信から受け取る値をファイル票と対応付ける必要がある。 [信頼済み票](../../../crates/workspace-files/src/ticket.rs) [内容の版](../../../crates/workspace-files/src/values.rs)
- 通常Web編集の書き込みは `runtime/files/owner.rs::run` が一件ずつ起こす。受理済みのJobは、待機終了後も `OperationPool` と監視が物理処理を持つ。所有者が観測した `TargetEffect` で失敗・不明・確定した書き込みを区別する。 [通常のファイル所有者](../../../crates/server/src/runtime/files/owner.rs) [通常の結果](../../../crates/server/src/runtime/files/write.rs)
- Bの通常operator要求の入口は現在4KiB。読み取り側の最大本文は既存の通常ファイルで512KiB、単純JSONの最大エスケープは6倍。保存の専用エンベロープへ入力予算を選択する箇所が必要。保存と応答のJSONに元の資格を広く公開する必要は無い。 [専用HTTP](../../../crates/server/src/runtime/bridge/dispatch/operator.rs) [operatorの基本制限](../../../crates/tasks/src/machine_operator.rs) [既存ファイルの上限](../../../crates/workspace-files/src/limits.rs)
- 実プロセス確認は既存の `raw_link` と端末クライアントの専用チャネルを利用できる。元Bで作った依頼の引受と成功した実行を、Rust/Node拡張と一時環境の両方で用意できる。 [実接続スモーク](../../../scripts/smoke_machine_operator.py)

## 設計への申し送り

- 物理的な保存の所有と結果の観測を区別する。元アプリと資格の照合は保存前に戻って実施する。待機者が切断した時点で置換を一律に失敗扱いすると、重複した再送につながる。
- テキストは受付でだけ保持し、結果記録には元の認証・版・ステータスを残す。自然な失効は元の依頼と引受の寿命に沿わせる。
- 合同の書き込み枠は、許可された実処理にのみ割り当て、Bの上限で通常のreadや既存openを止めない。通常Webが待つ場合は枠の解放で起こし、常時ポーリングを導入しない。
