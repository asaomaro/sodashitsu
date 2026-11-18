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
