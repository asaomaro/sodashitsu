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

D7/D8で取消試験の前提を是正した後、不要なB watcherを撤去した。最終候補の正しい完全取消と関連server137/wire11/Web20件成功をrootが確認し、T2を完了した。撤去と試験の最終版はcross/fresh finalでも確認する。

### T3 第1回

CHECK: ok / FINDINGS: 0。独立Terra medium contextで、任意の同一接続closure、Git owner/verify/close、失効時の結果破棄、関連6ファイルを静的点検した。client168件・Git DOM12件の実行結果はrootが別途確認する。

### T3 rootの補足確認

`WorkspaceSession.vue::gitSupported` がsetup時のboolであり、同scopeのrebindで更新されるcapabilitiesへ追従しない点をrootが確認した。`App.vue::viewKey` はscope_id、restoreBindingはrebind/resumeで同じcomponentを使うため、新Gitだけreactiveな判定へ変更し、同一instanceのprops更新を実DOMで回帰確認する。独立点検の件数へroot発見分を混ぜず、修正後に第2回を掛ける。

## 最終独立レビュー

全タスクと配布受入・固定コミットの起動確認後に別contextで実施する。現時点では未実施。

- T3 root補足: 初期値固定のgitSupportedをcomputedへ変更した後も、Appが初回identity.capabilitiesを渡すため同realm再接続の更新が届かないことを確認。current binding getterとApp reactive refへ修正（D10）。同一App/WorkspaceSessionのDOM負対照・正例を実施し、全T3差分をR2へ渡す。

- T3 R2: CHECK: ok / FINDINGS: 0。App/current binding getter、computed能力、owner、エラー失効を含む固定差分を独立点検。rootの復元cmp3件は個別exit0、関連unit178件とDOM14件成功を確認しT3を完了とする。

- cross R1: CHECK: ok / FINDINGS: 0。四POSTの制約・actor/caller・OPEN/stream退役・B子回収と、Web初回/再接続capabilities・現在binding・結果/focusを横断点検。D11の初期cap採取順の修正を含む。T4全利用試験成功、root source/asset照合を確認。最後のfresh finalはtest通過後に別コンテキストで実施する。

## 最終独立レビュー R1

- must 0 / should 0 / nit 1。実装担当と異なるfresh contextのTerra mediumがbase `0eb42332` からfixed product `2c94f8b5` 全差分を確認。要件・所有・取消・画面復帰・規約・内部証拠を点検し、製品コードの実欠陥は検出しなかった。一次資料はrootの直接照合で補う。
- [nit][conv:-] architecture.md:51 がBの追加明示監視を実在するものとして記述し、D8の撤去判断と不一致。既存IO→handler終了→broker取消/回収へ更新しD8を参照する。対応: rootが文書のみ最小修正し、差分の再点検へ渡す。

## 最終独立レビュー R2（文書修正差分）

- must 0 / should 0 / nit 0。R1の取消経路の文書指摘は解消。文書だけの修正につきテストを重複実行しない。通算must0/should0/nit1、未解消0。
- root: coverage --strictはAC10件・tasks4件・gap0、要求の通常ログインWebで選択BのGitを読み同じ端末へ戻る価値を、実SSH/Git/PTYと配布DOMで確認した。一次ソース・固定TSとの直接照合はresearchとroot scratch記録に対応。移行/互換処理や別Git runnerは追加していない。レビュー補助は複数ownerと取消の制御フローを跨ぐためwalkthrough.mdを添付する。
