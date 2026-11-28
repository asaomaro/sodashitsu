# レビュー · 端末vendor単体検証

## タスク点検ログ

- T1: 試験のみの変更のため個別taskcheckを省き、crossで確認する。
- T2 R1: 別コンテキストのTerra mediumによる正確性・規約点検。CHECK: ok / FINDINGS: 0。固定lock照合、実ソース参照、4構成分離、失敗伝播・集計・一時workspaceを対象とした。

## 主担当の一次照合と静的点検

- OSCの既存契約16フィールド、std65536/no_std指定容量、完全BEL/ST、取消後の復帰と実ソースを直読した。タイトルは32件・最古の除去・末尾からpop。試験は独立の契約値を使い、製品ロジックの変更は無い。
- T1の既存6関数とwindow_titleは維持し、境界正例・超過・順序を確認した。T2は実vendorのmanifestからlib pathだけを実checkoutへ向け、例/結合試験の定義だけを隔離manifestから除く。
- 固定fixture lockは前作業の68packageと同一（SHA256 a6ae9271d6b1325056a12cb47cbad3f04aaf1c41546f1a189a5c9ee8caf18dfe）。root lockの全identity集合への包含は調査時に照合済み。依存辺が同一という主張ではない。
- 両ソース凍結と静的確認を終え、1名のCargo担当へ実行を許可した。crossと最終レビューの判定は別途記録する。

- cross R1: T1試験差分と4構成入口の整合を別コンテキストのTerra mediumで点検。CHECK: ok / FINDINGS: 0。

- T2実入口の異常系検証: lock identity不一致はrunnerが拒否したが、その前にscripts/smoke既存の共通cargo buildが1回起動するとfake Cargoで検出。root静的点検およびT2 R1はこの呼出順を見落とした。実Cargoは未起動。分岐を最初のcaseへ移して再点検・同異常系で確認する。 [conv:-]

- T2 R2 / cross R2: 共通build前へ新分岐を移した差分と実行の整合を再点検。各CHECK: ok / FINDINGS: 0。rootも開始から終了までの呼出経路を直読し、fake異常系と実Cargoの再実行を許可した。

## 最終レビュー R1

- 実装・点検担当と別の新鮮なコンテキストのTerra mediumが、要件・目的・全差分・内部ソースと検証証跡を確認。CHECK: ok / FINDINGS: 0。must 0、should 0、nit 0。rootもAC4/4の被覆、実試験集計、外部worktreeのsmoke成功とconfig復元を直接確認した。
- 差分は既存試験と単一の手続き的検証入口で、製品モジュールの責務移動や複雑な状態遷移は無い。別walkthroughは不要と判断した。
- 人間によるPRレビューは未実施。利用者の指示に従いlocal commitで継続し、全移行完了までpush/PRを行わない。
