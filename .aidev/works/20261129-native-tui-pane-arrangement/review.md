# レビュー: 通常TUIの同一タブ配置調整

## タスク点検ログ

- T1 R1: Terra mediumの独立context、CHECK: ok / FINDINGS: 0。domain・private wire・actor・新規HTTP試験までを読み、正確性と規約を点検した。追加境界試験はruntime前であることを明示し、実行検証はrootが続ける。外部TSとの一次照合はrootが担当した。

- T2 R1: Terra mediumの新しい独立context、CHECK: ok / FINDINGS: 0。通信分類、選択画面、物理入力、候補照合、描画・ACK・最終Verify・再描画までの差分を点検した。実行と負対照はrootが担当。

- T2 R2: R1後に見つけた待機中Quitの限定修正とactual Viewerの回帰試験を、同じ独立Terraが再点検。CHECK: ok / FINDINGS: 0。

## タスク間の独立点検

- cross R1: 実装者・T1/T2点検者とは別のTerra mediumコンテキストで、木編集・private契約・TUI復帰・実TTYの不変条件を点検。CHECK: ok / FINDINGS: 0。正式スモークとfresh finalはこの後に実施。

## 差分全体の独立レビュー

R1: 実装・taskcheck・crossとは別のTerra mediumコンテキストで、base `bbf449d2` から `1fbe1bbc` と最終試験記録を点検。要件・価値・正確性・規約・保守性を確認し、CHECK: ok / FINDINGS: 0。must 0 / should 0 / nit 0。rootもAC全13件と実行範囲、対象外と固定受入重みを照合した。

## レビューガイドの要否

複数責務の状態遷移を含むため [walkthrough.md](walkthrough.md) を付けた。確定コードの非自明な証明と入力再開順だけを案内し、実装の逐語再掲はしない。
