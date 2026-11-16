# テスト結果: current domain / owned persistence / Source / baseline Vue

## 実行したもの
- `cargo test -p sodashitsu-domain`: 30 unit + 1 compilefail = 31 passed / 0 failed / 0 skipped（t2-positive.log）。
- `cargo test -p sodashitsu-server --lib`: 初回123 passed / 1 current-fixture期待値 failed / 0 skipped。productは変更せず、そのテストをcurrent content/project_dir/views期待値へ揃えて指定1件を再実行しpass（t6-server-fixture.log）。全124固有テストは未解決失敗0、123は再実行で水増ししない。
- `pnpm --dir web test`: 267 passed / 0 failed / 0 skipped（t6-unit.log）。
- current actual browser/SFC: 7固有passed / 0 failed / 0 skipped（t6-browser.log）。既存IME/clipboard/焦点・分割/zoom・mouse/paste・display owner回帰5と、current private app restore1、fake transport/real SFC stale status境界1。負対照復元後new2も再pass（t6-restored-browser.log）、固有件数へ加算しない。
- 子の固有件数は31+124+267+7=429。外部release実行/負対照/同testの再実行を加算しない。
- current CLI stateは`client.rs::run`からdomain SessionDocument::parse/to_jsonを直接使う（同current型へ自動追従）。旧pane reader/別adapterの追加無し。新semantic CLIは04。
- Vue typecheck/build、Rust全workspace/all-target check、各task source clippy -Dwarnings、cargo fmt -- --check は各raw logに成功出力。既存server integration fixtureのunused Duration warningは隠していない。

## 受け入れ基準ごとの判定
- AC1: 本子producer範囲pass。required nullable project/current content/view値、pure plan/実project metadataと現在版/anchor/配置上限。実宣言catalog/admissionは03。
- AC2: 本子producer範囲pass。UUID/current保存roundtrip、actual Hub restore/close/restart/terminalだけのslotとspawn、actual rename/cleanupとcurrent Source公開、Registry先行/版同lock/失効watch順。実admitted app APIとauthor表示結合は後続と親。
- AC3: baseline範囲pass。appへTerminalPaneを置かず未提供を明示、既存terminal/displayを保持。main/追加viewは05。
- AC5: 本子producer範囲pass。caller drop/accepted保存lease/monitor、commit中deadline、Replaced/cleanup/error、公開前fault競合回帰。semantic call journal/30秒/実grantは03。
- AC6: 本子範囲pass。64総pane/64view/8tab view、key/project/view ID/encoded limits、有限monitor2/IO pool2/32Hub queue、revision安全整数上限・枯渇を保存前拒否。OS heap/CPU保証ではない。
- AC7: 重要6taskcheck/全cross通過。T3 R1 must1は実回帰/修正/R2=0で解消。33 single-policy negatives指定FAILED/実buildまたはtransform/exact source・必要dist復元、committed外部release smoke pass。fresh finalはreview工程。
- AC-I5: 本子baseline範囲pass。terminal/display visible set分離、real browser入力/IME/paste/焦点/分割/zoom/狭幅と旧statusでappへterminal非mount。selector/追加view/dialogは05。

## 失敗の証跡
正式testラウンドでは失敗していない。以下はcodingで観測し記録後に修正した旧fixture期待値の実出力（productへ救済readerを追加せずfixtureだけ追従）。

```
$ cargo test -p sodashitsu-server --lib
---- runtime::extensions::tests::domain_snapshot_preserves_ids_and_native_fields stdout ----

thread 'runtime::extensions::tests::domain_snapshot_preserves_ids_and_native_fields' (3617443) panicked at crates/server/src/runtime/extensions.rs:411:9:
assertion `left == right` failed
  left: Object {"content": Object {"cwd": String("/tmp"), "kind": String("terminal"), "shell": String("/bin/sh")}, "id": String("1d31d3a2-1291-45ea-a8ac-9857832778aa"), "label": Null, "project_dir": Null, "tabId": String("71560ab9-fe29-4941-a651-2e5adc6378f6"), "views": Array [], "workspaceId": String("137dcfc4-f86b-44db-8094-11f517cbb5e4")}
 right: Object {"cwd": String("/tmp"), "id": String("1d31d3a2-1291-45ea-a8ac-9857832778aa"), "label": Null, "shell": String("/bin/sh"), "tabId": String("71560ab9-fe29-4941-a651-2e5adc6378f6"), "workspaceId": String("137dcfc4-f86b-44db-8094-11f517cbb5e4")}


failures:
    runtime::extensions::tests::domain_snapshot_preserves_ids_and_native_fields

test result: FAILED. 123 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.56s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

その他coding初回のW import漏れ、T3 derive/test-utilのcompile失敗、T6 negativeのNo tests foundはそれぞれt6-unit-initial-failure.log/t3-initial-*.log/t6-negative-renderer-initial-no-tests.logにraw保存。No tests foundはnegative成功に数えず、実test名で取り直したFAILEDだけを採用した。

T3の公開前fault回帰は修正前の実Hub/actual cleanup/Controller退役interleavingで指定FAILED（t3-before-fix-publication.log）を確認後に修正。33負対照はT1=7/T2=4/T3=7/T4=4/T5=6/T6=5。各t*-negative-*.logとrestoration JSONに実コマンド/指定FAILED/完全復元SHAを保持する。

## 起動確認（smoke）
独立committed worktree @599022c、別Cargo targetで現在domain31、実Hub/private app restore等4、current embedded serverの実served Vue/SFC境界2をrelease確認。恒久22設定はfinallyでexact bytes/SHA427c19167271f5dfbfc0ac012ab88caff2c37afb1ec0213a3faa8dc8311eb7a2へ復元し、外部tracked clean。external-smoke-env.json参照。

本子はcurrent保存/値/通常表示を更新し新しい利用者向けmutation入口を足さないので恒久commandを追加しない。新app API/CLI/UI入口は03〜05/親で恒久smokeへ加える。親の全22+新入口は全子後の結合時だけ実行する。

```
smoke: 20261116-native-plugin-applications/02-domain
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-plugin-applications に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-domain

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --lib runtime::panes::hub::app_tests

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 120 filtered out; finished in 0.22s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && pnpm --dir web exec playwright test browser.spec.ts display-ui.spec.ts --grep 'restored app content|app content unmounts'

Running 2 tests using 1 worker

(node:3629936) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/browser.spec.ts:450:1 › restored app content has no terminal renderer or terminal subscriptions
[2/2] tests/display-ui.spec.ts:244:1 › app content unmounts the terminal even while old terminal status is still present
  2 passed (2.9s)
smoke: pass (exit 0, 3 本)
```

## 未検証の穴（skip / 環境不足）
- 03: actual admitted宣言/current run/grant/revisionでの構成選択確定、App Broker/semantic operation登録・queue→実send→作者返答/journal/deadline/停止・結果/known IDと認証API。pure AppEdit/Source revision自体をpermission証明にしない。
- 04: current real Rust/Node SDKとsemantic CLI/prefix/TLS/uint64/lost reply。現在CLIのstate parseだけで全CLI完成としない。
- 05: actual AppClient/catalog/current Primary/ViewHost/selector/project/dialog/focus/7配置/accepted owner。現在の明示未提供placeholderはmain app完成ではない。
- 親: 実SDK/provider/current authority/API/CLI/servedVue全結合・全browser/恒久smoke、通常再起動のapp現宣言への収束。SFC fake transportやinternal State fixtureで代替しない。
- 他OS/正式PSS・CPU・latency/desktop/TUI/残業務機能は上位native移行の未完task。未測定・未検証を受入済みとしない。
