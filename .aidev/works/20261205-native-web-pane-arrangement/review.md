# レビュー — Webの同tab配置

## 上流文書点検
- requirements: fresh Terra medium、文書だけの内部一貫性。CHECK: ok / FINDINGS: 0。

- design: fresh Terra medium、design.mdのみの内部一貫性。CHECK: ok / FINDINGS: 0。

- tasks: fresh Terra medium、文書だけの内部一貫性。CHECK: ok / FINDINGS: 0。

## タスク点検ログ
- T1 R1: fresh Terra medium、通常HTTP route/normal grant/既存TUIとbridge試験差分を点検。CHECK: ok / FINDINGS: 0。rootの `cargo fmt -- --check` と限定 release `arrangement_plan` 3件が成功（0失敗）。証拠: `.git/aidev-notification-fixtures/local-work-inspection-primary/web-pane-arrangement-t1-server-v1.{log,json}`、exit 0、246.690秒、log SHA256 `cba02f596890934c79a902ca0be53e8480b158bb519bdb1f20524b6c64d58909`。

- T2 R1: fresh Terra medium、正確性・規約適合。CHECK: findings / FINDINGS: 2。
  - [must] Replace Preparedで追加visible runのpaneがBeginの存続端末に属することを未検査。未知paneを含むAfterでも確認へ進める。`web/src/pane-arrangement.ts:37` [conv:-]
  - [should] Verify失敗時はsource所属だけでpeerの現在状況を表示しない。`web/src/components/WorkspaceSession.vue:2068` [conv:-]

- T2 R2: fresh Terra medium、R1修正差分。R1の2件は解消。CHECK: findings / FINDINGS: 1。
  - [must] Verify失敗後の現状取得中の切断でvalidがfalseとなりrecordがcheckingに残る。再接続後の再照合へ戻れない。`web/src/components/WorkspaceSession.vue:2068` [conv:-]
  - taskcheck上限2回。追加のtaskcheckは増やさず、実browser回帰REDと修正後の影響範囲の独立再レビューを最終reviewに引き継ぐ。T2チェックはまだ付けない。

- T2 R2の修正: checkingの完了をrecord同一性で行い、旧接続の観測文面は破棄してunknownへ戻す。実browser RED2を保存してから修正しWeb build成功。taskcheck3回目は行わず、修正の独立再点検と回帰GREENは全体test/fresh finalへ引き継ぐ。

## 最終独立レビュー
未実施。
