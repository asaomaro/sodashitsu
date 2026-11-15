# 決定記録

## D1: 通常性能比較の依存解除後に旧artifactを削除
- 背景: root rgでreference_engine.mjsが旧output helperとquery-metadata-sources.jsonを読むと確認。
- 決定: 使用するガード/現在必要なfrozen identityだけ性能側へ直接移し、旧oracle/未使用atomic installer/比較期待値は移さない。T1後にT2で純削除。
- 理由: 性能調査を残し、不要互換基盤を別名で丸ごと残さない。
- 影響: research/architectureは既存sourceの単純な依存切替で省略。designの実物アンカーと原本hashをrootで検証、重要T1/cross/fresh final実施。

## D2: current consumer資料の残存案内を包括同期
- 背景: cross R1でnative-json/RPC/registration/state/trust/hostにも「端末/旧tools整理は後続」と旧計画停止の説明が残ると指摘。
- 決定: current6資料を削除済み範囲と後続の製品統合/OS/性能に分けて同期。保存は通常の協調lease制約だけを説明する。progress N0cも実確認済み事実へ書き直す。
- 影響: T2 current資料対象へ6fileを追加、unplanned_lookups=1。過去対抗review/測定raw/.aidevは歴史として保持し、current policy/progressで失効範囲を示す。
