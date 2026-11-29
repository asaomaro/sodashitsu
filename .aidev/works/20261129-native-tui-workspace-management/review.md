# レビュー記録

## タスク点検ログ

- T1 R1: 独立 Terra medium。domain/protocol/server と実private接続試験の差分を正確性・規約で点検し、指摘0件。rootのrelease実行検証と必要な負対照は別途続ける。これを実行検証済みの意味では使わない。

- T2 R1: 独立 Terra medium 指摘0件。接続・入力・応答分類・元runへの復帰を点検。
- root追加発見 D10: 同一scope再表示による既存tab_return消去を修正。実Viewerの同scope保持/別scope破棄試験と、旧無条件clearへの実負対照で検出した。
- T2 R2: D10限定差分を独立再点検し指摘0件。同scope、明示switch_to、別scope、機器のViewer再生成との整合を確認。T2 taskcheck上限2回。

- cross R1: 新規独立Terra medium、指摘0件。全workのproducer→consumer、digest/status、元runへの復帰と入力所有、D15の見出し修正、実TTY fixtureの観測を横断点検。rootが実行中の最終候補検証の結果を先取りして合格と扱わない。

## 独立最終レビュー R1

fresh Terra medium、全workの要件・価値・正確性・規約・保守性を点検。

- [should] 最後のworkspaceの終了確認に、確定するとTUIも終了することを明示する。 — 根拠: crates/tui/src/view/tab/workspace_management.rs:115、design.md「操作画面と入力」 [conv:-]

文言だけを修正し、既存last-workspaceの完成VT観測へ終了予告のassertを補強する。修正差分の独立再レビューと固定候補の関連起動検証を行う。

## 独立最終レビュー R2（修正差分）

同じ独立Terra mediumが実ファイルの文言と完成VTのassertを再点検し、残指摘0件。R1 should1は修正済み。新候補の関連実行と別worktree smokeを再確認してから承認する。

## 着地判定

修正候補v3の別worktree起動を含め163 unique合格、失敗/skip0。独立最終の通算はmust0/should2/nit0でshould修正済み。基準11・gap0。walkthroughで責務・復帰と制限を整理し、固定重みのworkspace-managementだけを受入へ更新した。

## 最終記録照合 R3

- [should] test-result冒頭の未受入という時点記述を、受入済みの進捗台帳・レビュー記録と同期する。 — 根拠: test-result.md:5、docs/migration/progress.jsonのworkspace-management [conv:-]

修正済み。製品・fixture・候補・検証結果は不変。記録の再点検で一致を確認し、同じ163 uniqueと最終正式smokeを再利用する。R1の製品説明should1とR3の記録should1で通算should2。

R4: 同じ独立TerraがR3の記録修正のみを実読し、残指摘0件。全体テストと起動確認の追加実行・再加算はない。
