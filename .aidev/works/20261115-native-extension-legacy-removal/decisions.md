# 決定記録

## D1: full/autonomousで未使用実装と拡張oracleを削除
- 背景: ユーザーが互換不要と明示、先行workでnativeへ直接接続し旧export/feature解除済み。
- 決定: 旧sourceと専用データを物理削除し、流量/環境の通常試験を手製nativeへ置換。新しいreader/bridgeなし。
- 理由 / 代替案: 使用しないcodeを名前だけ変えて残さない。削除による実RAM低下は主張しない。
- 影響: 端末とtools/compat/旧台帳は親T3で削除。旧contracts入口は先に解除し現在の受入から外す。旧toolが廃止fixtureを参照しても実行しない。

## D2: 既存の正常process/queue/保存/権限を維持
- 背景: NodeはJS拡張の通常実行に必要で、環境capability除去やnativeクラッシュ後leaseは移行処理ではない。
- 決定: sourceの動作変更なし。persist lock冒頭の旧Node説明だけ現行lease説明へ置換する。
- 理由 / 代替案: 単語一致で安全な通常機能を削除しない。
- 影響: 旧oracle一致を使わず試験、T3はtest/review/deliverで消化する。
