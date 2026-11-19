# 固定した作業先のファイル保存のレビューガイド

固定して読み取ったファイルの保存は、元の物理プロジェクトと、読んだ通常ファイルのmetadataと内容の版を照合する。読み取り票はRustの型で通常の編集と区別される。 [読み取り票](../../../crates/workspace-files/src/ticket.rs)

```mermaid
flowchart LR
  Read["固定PJを確認して読む"] --> Ticket["物理PJとファイルの版を保持"]
  Ticket --> Check["元の親FDから版を照合"]
  Check --> Prepare["同じ親に一時ファイルを準備"]
  Prepare --> Allow["最終版・期限・権限を照合"]
  Allow --> Commit["置換と後処理を監視"]
```

保存の種類にかかわらず最終の版照合、コミット許可、置換を共通にする。待機の終了後も実操作を所有し、書き換えと一時領域の後処理をそれぞれ監視する。 [保存処理](../../../crates/workspace-files/src/fs/write.rs) [検証記録](test-result.md)

後続のA/B通信では、保存の受付と結果を同じ稼働中の担当と読み取り票に結び付ける。 [設計](design.md)
