# レビュー記録

## タスク点検ログ

### T1 R1 — 独立Terra medium

```
CHECK: ok
FINDINGS: 0
```

対象はprotocol/server横断購読の未コミット差分のみ。normal資格、1WS所有、weak世代、解除・置換・失効と既存workspace購読の独立を点検。root固定ソース t1-formatted-v1 (1840 inputs / SHA256 055c91b1e91edd6b4fab1bcbe14639fa8683f8ed76dc2bfb09e99ea8b927ec0c)。この時点でprotocol通知21件pass、server通知試験はコンパイル中であり完了判定はまだ行っていない。

### T2 R1 — 独立Terra medium

```
CHECK: ok
FINDINGS: 0
```

対象はT2のcrates/tui差分のみ。same-WSのon-demand購読、解除ACKの照合、選択の完全な所属、共有判断、入力復帰、既存scopeを点検。root候補 t2-formatted-v2（1842 inputs / SHA256 a51f6976e3bb089b1e954a6afdb1a874986af6e19f8c860f08adebab10815a73）。この時点でTUI release試験はコンパイル中。

### cross R1 — 独立Terra medium

```text
CHECK: findings
FINDINGS: 1
- [should] .aidev/config.ymlのsmokeCommandsに新しい固定候補入口が未登録。tasksの正式入口対象を満たさない。[conv:-]
```

新入口を既存の固定バイナリsmokeと同じsmokeCommandsへ登録した。SODA_TEST_FIXED_BIN_DIR、Node/Playwright・Python依存は既存の固定候補試験と同様に利用者が指定する。正式実行ではworkの対象5コマンドを一時選択しconfig bytes/modeをfinally復元するroot driverを使用する。R2はこの修正のみを点検する。

### cross R2 — 修正差分の独立再点検

```text
CHECK: ok
FINDINGS: 0
```

smokeCommandsへの新入口登録を確認。正式実行は次工程であり、点検を実行済みと数えない。

## 最終レビュー R1 — fresh独立Terra medium

```text
CHECK: findings
FINDINGS: 1
- [should] 実PTYのページ移動とマウス報告注入がdesign AC-I3/I5で必須なのに、test-resultは単体試験だけで通過扱い。実外側PTYで画面外の行へのページ移動・確定/取消と、マウス報告の選択・判断・入力隔離を確認する。[conv:-]
```

製品の不具合は観測されていない。試験範囲と受入主張の不一致としてcodingへ戻し、要件・設計を緩めずT3実PTY試験を補う。修正差分の独立再レビューを掛ける。

## 最終レビュー R2 — 修正差分の独立再点検

```text
CHECK: findings
FINDINGS: 1
- [should] mouse報告注入時は通常入力先AなのにBのraw receiptを観測しており、Aへの漏れを検出できない。実際の通常入力先のバイトを記録して確認する。[conv:-]
```

ページ移動は解消。通常入力先Bのraw paneが稼働する最初の一覧でmouse報告を注入し、その実receiptと選択・共有判断を照合するようT3を修正する。Aへ移った後のページ移動は別に維持する。

- [should] R2の正式な差戻し記録（上のR2と同一指摘、追加欠陥ではない）：実際の通常入力先をraw receiptで観測する。rootがreview startより先にR2を追記したためCLIの当ラウンド増分検査が拒否した。追加欠陥として二重計上せず、R1+R2の通算should2とする。[conv:-]

## 最終レビュー R3 — 観測先修正の独立再点検

```text
CHECK: ok
FINDINGS: 0
```

R1のページ移動・マウス実注入と、R2の実際の通常入力先の観測を解消。単体だけの主張を実画面へ補い、同じ通常候補で確認した。R3実施中の正式v6はreviewerが未完了と明記し、rootが終了後にexit0と全入力の前後一致を別途確認した。通算はmust0/should2/nit0（CLI記録用のR2同一行は追加欠陥に数えない）、残指摘0。
