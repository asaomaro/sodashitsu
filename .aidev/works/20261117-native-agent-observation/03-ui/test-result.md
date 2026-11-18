# 実装中の検証記録

## T1: strict DTO / current HTTP transport
- 新規28 unit（model12 + transport16）成功、vue-tsc成功。`t1-positive.log` / `t1-typecheck.log`。全変異復元後の全web回帰439成功（既存411 +新28、0 skipped）、`t1-web-regression.log`。同じ28を439へ再加算しない。
- Raw UTF8/bytes/depth/nodes/duplicate・escaped duplicate、strict root/target/agent shape、canonical nil/distinct UUID、version/time/evidence/相関、fixed matched error、actual streamed bound/reader cancel settlement、Cookie-only JSON/no-store/current epoch/late cancelを検証。入力grantやPID/path/kind/stateは要求へ追加しない。
- 20論理/22variant（相関3fieldを同一論理guardの3variantとして計上）。各1siteを変異し実Vitest transform/run→指定title FAIL/exit1を確認、finallyで全source bytes/SHA256復元。compile/transform errorやtest timeoutは陰性に数えない。原文は `negative/*.log`。
- private HOME/TMPDIR/PATH/Node26/corepack cache。最初の全回帰はprivate HOMEのbrowser cache未指定で2suite起動失敗、426 pass/13skipとなった。生出力`t1-web-initial-browser-env.log`。既存tool browser cacheをPLAYWRIGHT_BROWSERS_PATHへ明示し、同じ全回帰439/0skipへ再実行した。製品不具合/負対照/未検証としては数えない。実ユーザーのbrowser profileは使わない。
- T1 taskcheck R1 zero。actual one-promise owner、native dialog/App、実API→served DOM/IME/focus/PTY、正式外部smoke/最終reviewはT2〜T4/親へ残す。

## T2: current view owner / actual settlement
- 新規36 unit成功、vue-tsc成功（`t2-positive.log` / `t2-typecheck.log`）。T1の28と異なるowner test。明示open/refresh、one actual promise/latest intent、close/同一context再open/context5field/PJ ABA/phase/epoch/hidden/deletion/known stopped/未確認、late/admission前close、時計/5秒期限、固定error、dispose実settlementを検証した。
- 12論理/17variant。context5fieldを1論理5variant、local/server deadlineを1論理2variantとして計上。physical slot、cancel通知、dispose待機、phase/epoch publication、timer失効、期限min、authoritative close、safe error、known-stopped guard、context比較、同一context再open generationを各1site変異し、実transform/runで指定titleのFAIL/exit1を確認。全source bytes/SHA256をfinally復元し通常36+型チェックを再成功。原文`t2-negative/*.log`。
- 最初の型チェックでテスト用readonly snapshotの時刻代入を検出したため、fixture構築+fake clockで修正した。製品不具合/陰性へ計上しない。App/native dialogの実結線・ブラウザはT3以降。
