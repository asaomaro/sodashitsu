# レビュー：通常TUIで既存のペインを別のタブへ移す

## タスク点検ログ

- T1 R1 — 別コンテキストのTerra mediumでdomain/protocol/serverの実装と試験差分を静的に点検。`CHECK: ok` / `FINDINGS: 0`。基準HEADは8ccf032d、固定入力はt1-ready-v10（全1224入力）。正確性・規約適合が対象で、実行テスト・負対照・T1の完了判定はrootが引き続き実施する。TUIと結合受入は未実装の後続タスクであり、この点検の合格に含めない。

- T1 R2 — v10の実行で検出したテスト前提の修正2ファイルだけを別コンテキストで再点検。`CHECK: ok` / `FINDINGS: 0`。v10 baselineのSHA完全一致を確認して作った[差分](evidence/t1-r2-fix.patch)を使用。[一致の記録](evidence/t1-r2-baseline-proof.json)。保存結果後・fault前の停止位置と、未置換／置換済みの観測の整合を確認した。v11の実行と負対照はrootが引き続き実施する。

## 全体レビュー

未実施。cross、正式起動、最後の独立レビューは全タスク完了後に行う。
