# 決定記録

## D1: binary frameを独立leafで直接置換

- 背景: 親T2のJSON/拡張は多くのconsumerが結合する一方、binary frameのconsumerは診断CLIと同crate試験に限定される。
- 決定: binaryだけ先行し単一native形式へ直接更新、旧frameの受理/コマンドaliasは作らない。
- 理由 / 代替案: 十数fileで独立検証でき、互換shimを追加せずroot直列で進められる。
- 影響: full/autonomous。共通旧fixture索引は親T3の一括撤去対象で現行受入には使わない。

## D2: T3は後続工程で消化

- 背景: 外部committed smokeと最終reviewはcoding完了後に実行する。
- 決定: coding承認はtasks_done=2、T3はtest/review/deliverで完了後チェックする。
- 理由 / 代替案: 未実施の検証を先に完了扱いにしない。
- 影響: test-result/reviewへ実施結果を残してlocal着地後も次cleanupへ継続。
