# レビュー — Webの端末ペイン移動

## 上流文書点検
- requirements: fresh Terra medium、requirements.mdのみ、内部一貫性。`CHECK: ok / FINDINGS: 0`。root記録・承認済み。

- design R1: should1。同epochでの応答不明もVerify可能であることを明記し、別epochでのApply禁止と区別した。

- design R2: 修正範囲のみ再点検 `CHECK: ok / FINDINGS: 0`。

- tasks: fresh Terra medium、tasks.mdのみ。`CHECK: ok / FINDINGS: 0`。

## タスク点検ログ
- T1 R1 must1: 既存TUI試験の通常HTTP 404期待が新Web公開と不整合。rootが対象1件を修正前実行し400/404の実失敗を記録、試験仕様を現行公開に合わせる。

- T1 R2: 期待値の修正差分と固定UUID/警告除去だけを再点検し `CHECK: ok / FINDINGS: 0`。rootがrepo外fixtureで関連2件greenを確認。D6のrunner診断はrootの一次読解・実測。

- T2 R1: fresh Terra medium、T2 source/unit差分の正確性と規約を点検。`CHECK: ok / FINDINGS: 0`。root Web build＋unit184 pass。DOM/IME/focusはT3正式browserへ。

- cross R1: T1–T3間のscreen/transfer契約、配信・smoke・docsとbrowser期待の境界のみ点検。`CHECK: ok / FINDINGS: 0`。実ブラウザ未実行であることを区別した。

- T2修正 R2: browser R1で確認した成功後dialog残留に対し、同じconfirm button DOMをsending/restoringでも保つ最小差分を点検。`CHECK: ok / FINDINGS: 0`。元の選択・接続・focusRevision・dialog所有の条件とclose後Verify境界を維持。

- cross R2: 修正したdialogのrestoring表示とT3完了待ちだけを再点検。`CHECK: ok / FINDINGS: 0`。

## 最終独立レビュー

### R1（fresh Terra medium）
- [should] 確認へ押下でchoose/preparingに変わると焦点中のbuttonが削除され、confirm出現時に要約/戻るへfocusしない。designの確認段階とAC-I4に不足。根拠: WorkspaceSession.vue:1973 / PaneTransferDialog.vue:23 [conv:-]
- MUST0 / SHOULD1 / NIT0。D6/7/8と191 uniqueの重複除外は独立確認済み。他の追加指摘なし。実行なし。

### R2（R1修正差分と影響のみ）
追加 MUST0 / SHOULD0 / NIT0。R1の確認段階focusは解消。preparing時の同dialog所有/focus世代、confirm nextTickの同一connected/open dialog・stage/focus世代・現在focus、unmount失効を確認。送信中DOM/親選択・接続・認証の条件は維持。旧candidate-v2のBack focus実REDと最終candidate-v3同caseのCancel/reopen/自然PTYfocus/echo実GREENを独立確認した。影響外2case継続と191 uniqueも整合。実行なし。 [conv:regression-negative-control] [conv:e2e-observe-browser]

最終残指摘0、最終review通算 SHOULD1（修正済み）/MUST0/NIT0。ユーザー既定によりPR/人間レビュー待ちは設けず、strict/ledger検査後にmainへ履歴保持merge/pushする。
