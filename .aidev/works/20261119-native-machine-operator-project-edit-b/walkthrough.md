# 接続先Bの既存ファイル編集のレビューガイド

1. 既存の端末Actor専用チャネルが、読み取り・保存・状態の固定した三つのルートを受け付ける。保存の大きな入力だけに同時2件の枠があり、受信期限で返す。 [専用入口](../../../crates/server/src/runtime/bridge/dispatch/operator.rs)
2. Bが元の依頼、現在のActor、引受、run、元アプリ、物理プロジェクトを確認する。固定して読んだファイルの版と読み取り票を同じ依頼に保持し、本文は応答へ移す。固定ルートの解決先を発行直前にも確認し、管理用の `.soda` 配下への編集票を拒否する。 [通信文書](../../../crates/tasks/src/machine_operator/project_edit.rs) [Bの受付](../../../crates/server/src/runtime/tasks/operator/machine/project_edit.rs)
3. 通常ファイル編集とBの保存は実書き込み枠を共有する。Bの枠不足で票は消費されない。受理した仕事は票を一度だけ使い、元の認証と版を変更直前に再確認する。 [通常ファイルの所有者](../../../crates/server/src/runtime/files/owner.rs)
4. 実ワーカーと監視が物理効果と後処理を観測し、結果が不明な場合も元の票に記録する。同じ本文の再送は元の状態を返す。異なる本文は競合する。 [既存の状態型](../../../crates/workspace-files/src/status.rs) [検証記録](test-result.md)
5. 実ブリッジで保存受付後に個別チャネルを閉じ、別チャネルから処理中と確定結果を確認する。 [チャネル切断試験](../../../crates/server/src/runtime/bridge/service_tests.rs)
