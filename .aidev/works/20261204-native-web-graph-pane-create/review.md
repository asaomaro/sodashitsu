# レビュー記録

## タスク点検ログ

- T1 R1 / Terra medium / FINDINGS1: 期限と Drop の必須所有試験が不足。Bound 後の Drop が ledger と Named 行を維持し、期限・失敗確定後の遅延採用を防ぎ予約を解放する限定試験を追加する。未解決。製品コードの不具合指摘は0。
- T1 R2 / Terra medium / FINDINGS1: DropでBoundを維持する追加試験は指摘を解消。期限切れPendingの遅延採用拒否とは別に、期限内でFailedを確定してから予約削除までの遅延採用拒否を明示する必要が残る。対象限定で追加し、最終レビューで確認する。
- T1 修正結果: 製品コードを変えず所有試験3件を追加し、rootが各実行PASSを確認。R1のDrop/期限、R2の期限内Failedから解放までを対象に含む。taskcheck追加ラウンドは行わず、修正差分の独立確認をfresh finalへ引き継ぐ（D7）。

- T2 R1 / Terra medium / FINDINGS3: 新しい追加の送信前失敗時に旧結果を今回の結果として表示する、Webが最新receiptの飛び番/初回readbackのattempt>1を拒否する、IME EnterをpreventDefaultして変換確定を妨げる。修正前。TUI飛び番採用への当初指摘はrootのledger一次照合とdesign:77の照合後に点検者が撤回し、Web側の過剰拒否を指摘へ置換した。
- T2 R2 / Terra medium / FINDINGS1: R1の3件は修正を確認。新addの送信予約中に旧結果がbusy=falseで操作できる競合が残る。予約中は別のadd/continueを受け付けず、旧結果の操作を抑制する。未修正、対象限定で再現して直す。
- T2 R2修正結果: rootが予約待ち2件の修正前FAILを記録してからownerの世代付き予約とダイアログの旧結果抑制を追加。変更範囲のビルドとowner10件がPASS。R1の3件はR2で独立修正確認済み、R2の予約競合修正はD8に従いfresh finalへ独立確認を引き継ぐ。

## タスク間点検

- cross R1 / Terra medium / FINDINGS1: 同じowner/operationを知る別接続が続行した場合、TUIの直前観測が未確定だったことを理由に最新attemptを拒否して結果を回復できない。serverのsettled条件は操作の受理条件であり、readbackに中間観測の履歴は要求しない。Webにsettledの追加検査を要求する当初指摘は、rootの一次照合と点検者の再確認で撤回し、TUI側の過剰拒否に置換した。既知pane/run/名前の不変性を維持して最新値を採用する限定修正を行う。
- cross R2 / Terra medium / FINDINGS0: 改善したTUIの進行判定を接続/フォーム双方が使い、中間未観測の現在値と既知identityの不変性を両立していることを独立確認。操作受理の条件は不変更。rootの対象22件とfmtがPASS。
