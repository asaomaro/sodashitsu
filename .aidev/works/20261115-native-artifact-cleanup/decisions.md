# 決定記録

## D1: 通常性能比較の依存解除後に旧artifactを削除
- 背景: root rgでreference_engine.mjsが旧output helperとquery-metadata-sources.jsonを読むと確認。
- 決定: 使用するガード/現在必要なfrozen identityだけ性能側へ直接移し、旧oracle/未使用atomic installer/比較期待値は移さない。T1後にT2で純削除。
- 理由: 性能調査を残し、不要互換基盤を別名で丸ごと残さない。
- 影響: research/architectureは既存sourceの単純な依存切替で省略。designの実物アンカーと原本hashをrootで検証、重要T1/cross/fresh final実施。
