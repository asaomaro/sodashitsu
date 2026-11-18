# レビュー: 接続先のVue画面

## 文書点検ログ

### tasks R1
CHECK: findings
FINDINGS: 2
- [should] 接続先の切替をキーボードで実行・取消する検証とAC-I3をT3に置く。 — 根拠: tasks.md:17 [conv:-]
- [should] 保留結果台帳の満杯時と切替後に届いた旧応答を入力とする検証をT3に加える。 — 根拠: tasks.md:21 [conv:-]

### tasks R2
CHECK: ok
FINDINGS: 0
切替のキーボード操作、台帳の満杯と期限、旧応答の影響を検証する項目を確認した。

## タスク点検ログ

### T1 R1
CHECK: findings
FINDINGS: 3
- [must] エスケープ後の8 KiB上限を検査しないため受付前の拒否を不明として扱う。送信前bytesと正規413を確認する。 — 根拠: web/src/machine-client.ts:133 [conv:-]
- [must] 一覧のラベル・UUID衝突とSSH宛先の条件がRustと合わない。 — 根拠: web/src/machine-model.ts:86、web/src/machine-model.ts:120 [conv:-]
- [should] 照会・取消でも、受付時に確定したmachine IDを応答と照合する。 — 根拠: web/src/machine-client.ts:108 [conv:-]

### T1 R2
CHECK: ok
FINDINGS: 0
JSONエスケープ後の上限・確定413、一覧/SSHの登録条件、既知の接続先照合を再点検した。

### T2 R1
CHECK: findings
FINDINGS: 4
- [must] B2の復旧処理中にB3の通知が届くと、その最新接続の復旧が失われる。 — 根拠: web/src/App.vue:69, web/src/App.vue:129 [conv:-]
- [must] body読取の完了後に旧接続の応答を採用できる。 — 根拠: web/src/machine-scope.ts:104, web/src/client.ts:152, web/src/components/WorkspaceSession.vue:313 [conv:-]
- [must] 初回の監視購読が失敗すると、選択済みの接続先を停止せず、復旧も進めない。 — 根拠: web/src/client.ts:228, web/src/App.vue:84 [conv:-]
- [should] 接続先のアプリに、使えないローカルの表示・閉じる操作を提示する。 — 根拠: web/src/components/PaneView.vue:46, web/src/components/WorkspaceSession.vue:408 [conv:-]

### T2 R2
CHECK: findings
FINDINGS: 1
- [should] 監視購読が不正なACKを返すとscopeは停止するが自動再接続しない。 — 根拠: web/src/client.ts:214, web/src/client.ts:251 [conv:-]
根本の送信/表示、最新接続の併合、bodyの照合、確定した購読失敗の扱いは再点検済み。不正ACKも監視専用の既存の有界再接続へ入れた。R2上限のためcross・最終独立レビューで修正差分を確認する。
