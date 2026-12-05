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

- cross R1: fresh Terra medium、入口・契約・検証の接続。初回形式不正を1回修正後、CHECK: findings / FINDINGS: 1。
  - [must] 再起動後の配置はstate.layout一致とpane可視だけで、逆順や方向の誤描画を捉えない。置換後と再起動後のsource/thirdのDOM位置関係を確認する。`web/tests/web-pane-arrangement.spec.ts:70` [conv:e2e-observe-browser!]

- cross R2: 追加した置換後/再起動後のDOM位置の確認差分を独立再点検。CHECK: ok / FINDINGS: 0。root typecheck/diffcheck成功、receipt web-pane-arrangement-t3-geometry-static-v1 exit0/7.779秒。

## 最終独立レビュー

fresh Terra medium、実装者・taskcheck/crossとは別contextで全差分と全10AC/198 uniqueの証拠を点検。MUST: 0 / SHOULD: 0 / NIT: 0。T2 R2で引き継いだ切断catch修正、正式R1からのcloseNative/bodyとVerifybuttonのfocus修正、停止fixture修正も独立再レビューとして確認した。過去task/cross指摘は解消しており、finalの新規指摘へ二重加算しない。受入範囲で着地可。実行の重複なし、Linux local/他OS・遠隔・実OSIMEの区別を維持。

## 着地前検査

固定基準/重み/段階status/noteは着手前JSONと同一。progress --check/previousとaidev verify --strict、staged/unstaged diffcheckが成功。receipt web-pane-arrangement-deliver-checks-v1 exit0/0.556秒。19files +538/-51（.aidev除外、work全差分）。
