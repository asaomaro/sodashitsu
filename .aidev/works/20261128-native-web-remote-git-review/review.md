# レビュー記録: 選択SSH先のGit閲覧

## タスク点検ログ

### T1 第1回

CHECK: ok / FINDINGS: 0。実装していないTerra medium contextで、callerと現在のterminal actor、同じruntime/PJ、既存のGit子と二枠の所有、HTTP grant/preflightと実actorの試験を静的点検した。新しいGitのA/B許可や完全Close取消はT2の範囲であり、この点検へ混ぜていない。点検時は最終release test build中のため試験成功の根拠にはせず、rootが実行結果を確認してからタスクを完了する。外部一次照合はrootが担当した。

その後、通常HTTP試験helperのHostを実fixtureのauthorityへ合わせた。製品sourceの追加変更はなく、rootが試験差分と固定binary SHA・成功した関連51件を確認した。試験の最終版はcrossと最終独立レビューの対象に含める。

### T2 第1回

CHECK: findings / FINDINGS: 1。

- [should][conv:-] `runtime/machines/proxy.rs:391,410–455`：observerが先行is_closed確認後・openingの初poll前に消えると、Git用cancel優先selectが未開始のopeningを選ばず、その後のcleanupのopening.awaitが初めてOPENを発行してしまう。発行済みOPENの回収と、未発行なら送信せず終える場合を分ける。rootが追跡し、未pollを明示して終了する修正と決定的な試験を実装担当へ差し戻した。

型検査のE0502はdispatchのpath借用位置を早める最小修正で対応中。T2は未完了、修正・検証後に第2回でこの差分を確認する。

### T2 第2回

CHECK: ok / FINDINGS: 0。第1回の未poll取消と既発行OPENの回収、決定的な試験hook、dispatchのGit判定位置の移動を独立Terra medium contextで確認した。proxy.rsの修正済みsource SHA256 `f398b9325f3a13ba42868b6ae9f62a9f2d8f3bbe08a627bb26b76d3c246a2c0e` は保存sourceとroot比較で一致。点検時は修正後positive試験が未実行のため、T2完了は試験結果の確認後とする。

## 最終独立レビュー

全タスクと配布受入・固定コミットの起動確認後に別contextで実施する。現時点では未実施。
