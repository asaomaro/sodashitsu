# テスト結果 — Webの端末ペイン移動

## 実行したもの
- `cargo fmt -- --check`、`cargo test --release --locked -p sodashitsu-server --lib web_pane_transfer`: 3 passed / 0 failed / 0 ignored、261.713秒（compile含む）。root実UID・私有HOME/tmp/XDG、既存release target。記録: `.git/aidev-notification-fixtures/local-work-inspection-primary/web-pane-transfer-t1-server-v1.{log,json}`。
- 既存の関連TUI試験1件（下記）: 修正前1 failed、exit101、4.645秒。未知API404期待が通常API公開後の400と不整合。

## 受け入れ基準ごとの判定
最終利用操作は未検証。T1の通常HTTP/read-only・normal/session/bridge・run/zoom・shape/body境界のみ確認済み。

## 失敗の証跡
T1 taskcheck R1の指摘をrootが修正前に実行。原本ログ/receipt SHA保持、次は期待値の修正後にこの関連1件だけを再実行する。

```text
$ cargo test --release --locked -p sodashitsu-server --lib private_transfer_new_tab_preserves_runs_and_rejects_stale_plan -- --nocapture
running 1 test

thread 'runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan' (33754) panicked at crates/server/src/runtime/bridge/local_tui/tests/pane_transfer.rs:108:5:
assertion `left == right` failed
  left: 400
 right: 404
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan ... FAILED

failures:

failures:
    runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1568 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 起動確認（smoke）
未実施。T3コミット後に外部worktreeの正式結合を実行する。

## 未検証の穴（skip / 環境不足）
Vue/T3と正式受入は未着手。新機能の全guard変異、変更しないTUI/domain/他OSの全面検証は範囲外。

## T1関連試験の二つ目の失敗（修正前の生出力）
404期待修正後、同じ既存試験の後半でworktree_unavailable/different_worktreeが不一致。227.927秒、exit101。後続のguard試験はrunnerが先頭失敗で停止したため未実行。原因をfixtureのGit探索境界と製品差分で切り分ける。原本ログは `web-pane-transfer-t1-http-expectation-green-v1.{log,json}`。

```text
$ cargo test --release --locked -p sodashitsu-server --lib private_transfer_new_tab_preserves_runs_and_rejects_stale_plan
running 1 test
test runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan ... FAILED

failures:

---- runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan stdout ----

thread 'runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan' (36492) panicked at crates/server/src/runtime/bridge/local_tui/tests/pane_transfer.rs:279:5:
assertion `left == right` failed
  left: String("worktree_unavailable")
 right: "different_worktree"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1568 filtered out; finished in 0.16s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T1再確認の結果
- `web-pane-transfer-git-discovery-diagnosis-v1`: exit0/0.048秒。製品の固定Git queryと同じenvで、repo内.git配下はexit0・inside-work-tree=false、repo外/tmpはexit128/not a git repository。rootのfixture配置の影響を確認した。
- `web-pane-transfer-t1-http-expectation-green-v2`: exit0/5.852秒。HOME/tmp/XDGをrepo外の専用0700ディレクトリに移し、**同じ修正済みbinary**で既存移動1件と変更した認証guard1件だけを実行、2 passed / 0 failed。fmt pass。その他の成功済み2件は再実行していない。
- T1の固有試験数は **4**（新規3 + 既存関連1）。回数の再加算をしない。独立taskcheck R2 0件。既存の未使用/deprecated警告は残るが、今回追加したCopy drop警告は解消。

## T2実装単位の確認
- `pnpm --dir web build`（vue-tsc込み）と `pnpm --dir web exec vitest run tests/pane-transfer.test.ts tests/pane-transfer-operation.test.ts tests/client.test.ts`: exit0、12.801秒。wire3・lifetime2・client179 = **184 passed /0 failed**。root実UID、repo外0700 HOME/tmp/XDG。記録 `web-pane-transfer-t2-web-v1.{log,json}`。生成app.js/cssを本体と同じtaskに含める。
- T2独立taskcheck R1は0。実配信DOMとcompositionイベント境界・focus/PTY入力・再接続後の実結果照合は未実施、T3の正式結合にまとめる。

## T3準備と配布候補
- shell構文・Vue/TS型検査・Playwright列挙・diff-check: `web-pane-transfer-t3-static-v1` exit0、8.153秒、browser3件を列挙。実利用操作の実行ではない。
- `cargo build --release --locked -p sodashitsu-server --bin soda`: `web-pane-transfer-shipping-v1` exit0、129.916秒、製品HEAD `7eeda4ba865353331e2e31349832e6311de2d12d`。固定候補は `.git/aidev-notification-fixtures/web-pane-transfer-primary/candidate-v1/manifest.json`。soda・CLI・配信Web3点の識別を一度保存。
- CLIはserver/TUIを依存に含まない既存の証明と、CLI build HEADからCargo入力とそれ以外のcrateが不変である照合により旧候補から再利用。初回manifestのbuild HEADとSHAを保存。T3はfixture/docsのみで製品入力を変更しない。
- T3準備taskは完了したが、正式外部worktree結合と全ACの受入はこれから実施する。既存--web全件と専用--web-pane-transferを重ねて実行しない。
