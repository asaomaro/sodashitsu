# テスト記録: 専用会話操作

## T1 基盤段階の検証（タスク全体は未完了）

rootがsource author STOP後にcargo fmtを実行し、1766ソース入力をSHA/mode固定。domain/protocolの通常release/lockedテストを実行して前後一致を確認した。実装のWS/起動/送信/停止結線はこの時点で未実装であり、これをT1全体または製品経路の受入に数えない。

- コマンド: `cargo test --release --locked -p sodashitsu-domain -p sodashitsu-protocol --features sodashitsu-protocol/json`
- 結果: 315件pass（doc compile-fail2件を含む）、failed0。50.685秒。
- [生ログ](evidence/t1-foundation-domain-protocol-v1.log)、[終了コードとlogSHA](evidence/t1-foundation-domain-protocol-v1.json)。
- freeze SHA `1d7d0c4a4cd8f1f057c1b9126337346c562a7ca8c24654af44d75b0c88f6ca65`。修正された既存バグの負対照ではなく、新規基盤と関連既存テストである。

## T1 native起動証拠の部品検証

rootがsource author STOP→読解→fmt→1766入力のSHA/mode固定の順で実行。`cargo test --release --locked -p sodashitsu-pty --features process` は56件pass、failed0、22.285秒。native opt-inの初期image、普通spawnで証拠なし、別imageへのexecの不一致、scriptのfork前拒否、証明不能な子の実回収を確認。既存PTY入出力と回収も通過。前後の全入力一致を確認した。

[生ログ](evidence/t1-native-proof-pty-v1.log) / [終了コードとlogSHA](evidence/t1-native-proof-pty-v1.json)。freeze SHA `dbc4cf588d0d7de9097a7310954c16236689d11bea7da8881b354ab40d1c4181`。新規部品の検証であり、WS/起動/送信/停止の製品経路はまだ未受入。

## T1 統合v1: 試験クライアントの照会頻度による失敗

rootが固定sourceで通常release/lockedのserver libtestをビルド。コンパイル成功、Registry1件pass、実WS/PTY case1件fail。497.393秒（ビルド8分15秒）。固定libtestによるbacktrace再実行も失敗。管理WSは毎秒20要求（`crates/protocol/src/lib.rs:MANAGEMENT_REQUESTS_PER_SECOND`）だが、試験のPending照会は20ms間隔。本文とEnterの1秒待ち中に上限を超え、Close後のEOFをunwrapしていた。

製品のrate/期限を変えず、試験の全RPCを150ms以上にpaceしClose/error/actionの診断を追加した。初期の失敗を製品バグの負対照とは数えない。v2で境界・2端末の検証も加えて再実行する。

[全生ログ](evidence/t1-server-desktop-v1.log) / [コマンド・終了コード](evidence/t1-server-desktop-v1.json) / [診断の生ログ](evidence/t1-server-desktop-backtrace-v1.log)。実行前後の1769入力は一致。source archiveと初回libtestはprivate fixtureに保存済み。

```text
running 2 tests
test runtime::desktop_conversation::tests::duplicate_operations_are_never_reexecuted_after_expiry ... ok
test runtime::desktop_conversation::tests::authenticated_socket_starts_sends_and_stops_the_own_native_actor_once ... FAILED

failures:

---- runtime::desktop_conversation::tests::authenticated_socket_starts_sends_and_stops_the_own_native_actor_once stdout ----

thread 'runtime::desktop_conversation::tests::authenticated_socket_starts_sends_and_stops_the_own_native_actor_once' (1790540) panicked at crates/server/src/runtime/desktop_conversation.rs:545:60:
called `Option::unwrap()` on a `None` value
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::desktop_conversation::tests::authenticated_socket_starts_sends_and_stops_the_own_native_actor_once

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 1489 filtered out; finished in 1.14s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T1 統合v2: 再開始のfixture初期条件

3件pass、元の統合caseのReady待ち1件fail。456.425秒（build7分20秒）。2端末の分離・wrong actor/run/revision無書込・片側停止後の継続は成功。元caseは停止前に書いた `screen=approval` を同じdeviceのcwdに残したまま再開始し、新fixtureが承認待ちへ戻っていた。

rootは同じ保存済みv2 libtestをそのまま用い、旧fixture PIDの完全回収後にだけ試験controlのscreenを消す診断を実行した。5.165秒でcase全体がpassし、原因を確認。これは制御条件を補った診断で、正式passや製品の負対照として数えない。最小のtest-only修正を加えたv3の通常release/locked再検証で締める。製品sourceはv1から変えていない。

[全生ログ](evidence/t1-server-desktop-v2-paced.log) / [診断生ログ](evidence/t1-screen-reset-diagnostic-v2.log)。v2の1770入力は実行前後一致。

```text
running 4 tests
test runtime::desktop_conversation::tests::duplicate_operations_are_never_reexecuted_after_expiry ... ok
test runtime::desktop_conversation::tests::boundaries::registry_enforces_ticket_pending_and_receipt_boundaries_without_replay ... ok
test runtime::desktop_conversation::tests::boundaries::separate_devices_reject_cross_target_writes_and_stop_independently ... ok
test runtime::desktop_conversation::tests::authenticated_socket_starts_sends_and_stops_the_own_native_actor_once ... FAILED

failures:

---- runtime::desktop_conversation::tests::authenticated_socket_starts_sends_and_stops_the_own_native_actor_once stdout ----

thread 'runtime::desktop_conversation::tests::authenticated_socket_starts_sends_and_stops_the_own_native_actor_once' (1797094) panicked at crates/server/src/runtime/desktop_conversation.rs:651:33:
desktop did not reach Ready
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::desktop_conversation::tests::authenticated_socket_starts_sends_and_stops_the_own_native_actor_once

test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 1489 filtered out; finished in 13.69s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

診断の生出力:

```text

running 1 test
DIAGNOSTIC ONLY: removed persisted approval control after old fixture PID was reaped
test runtime::desktop_conversation::tests::authenticated_socket_starts_sends_and_stops_the_own_native_actor_once ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1492 filtered out; finished in 5.07s

{'diagnostic_fixture_resets': 1, 'exit': 0}
```

## T1 統合v3と関連機能の回帰確認

試験fixtureの承認待ちcontrolだけを停止後に削除する修正を加え、製品ロジックを変えずに専用会話4件が成功。domain/protocol最終版と既存operator・HTTP・保存を検証した。件数は同じcaseの再実行を重複加算しない。PTYの56件は前節の同一sourceでの成功を引き継ぐ。

| 実行 | pass | 秒 | 生ログSHA256 |
| --- | ---: | ---: | --- |
| t1-server-desktop-v3-screen-reset | 4 | 421.08 | `cd660a2cab35baafdcb978dbfe9287d7b8aa49f45b663f3e82d1c85978b8fee3` |
| t1-domain-protocol-final | 316 | 31.99 | `0ccf492f7eaadf51af72e4b43556c938ce4a0d0fcdbccf391ee9756cbfe83385` |
| t1-legacy-operator-requests | 17 | 3.121 | `9ac98c530680f642fdc69eb3541861e09642e6c13a0ffd281ec9d70f2e819ae1` |
| t1-legacy-http-operator | 14 | 5.662 | `2679a03c93fb98f5aca1f8ee3951f0536dd80355a5e1d1b11079854206618d7a` |
| t1-legacy-storage | 11 | 0.261 | `345451d24242faecbfdf3faea24b060d25993d1262ba5b971f34adc1b79d5210` |

全入力1818件のコードとmodeはfreeze `t1-integrated-v3-screen-reset`（SHA `2a90e898e3744af19b32e7b8363af8a1e6298249941d1ba0507e54e8f87a4773`）で実行前後一致。保存したserver実行体はlibtestであり、通常配布物の証拠とは区別する。通常default版の検証は別項に記録する。

## T1 追加回帰: プロセス所有と通知の入力

保存した同じlibtestでowner関連16件は成功（10.485秒）。protected input関連6件中5件は成功、通知返信の受付を待つ既存case1件がassertion失敗（7.061秒）。通常版のビルドと同時実行した結果であり、製品の退行かタイミング依存かは未確定。現時点ではT1を受け入れず、同一caseの直列再実行と必要なら保存済み旧版で切り分ける。fmt checkは成功。

```text
failures:

---- runtime::panes::hub::prompt_input::scheduled::tests::notification_reply_rejects_changed_screen_before_first_byte stdout ----

thread 'runtime::panes::hub::prompt_input::scheduled::tests::notification_reply_rejects_changed_screen_before_first_byte' (1807369) panicked at crates/server/src/runtime/panes/prompt_input/scheduled_tests.rs:188:5:
assertion failed: matches!(result.await.unwrap(), ReplyAdmission::Accepted)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::prompt_input::scheduled::tests::notification_reply_rejects_changed_screen_before_first_byte

test result: FAILED. 5 passed; 1 failed; 0 ignored; 0 measured; 1487 filtered out; finished in 7.05s
```

## T1 通常配布物と受入

通常default featureの `cargo build --release --locked -p sodashitsu-server --bin soda` は222.615秒で成功。実行した通常サーバーを不変コピーし、SHA `7d26f513141572cef6696724a4429d04ef897ad2885792d627af0dbf327bb9da`、75,901,488 bytes、mode0755を実行前後照合した。明示した隔離state/port・native C fixtureだけでAPI結合probeが9.410秒で成功。実AI CLIや実資格情報は利用していない。

新規端末・開始・専用actor・日本語複数行のbracketed pasteとEnter・同一票の再送で実行が増えないこと・承認待ちの無書込・完全停止・別run/paneでの再開始と旧pane保持・サーバー終了の完全回収・保存済みbindingの復元・自動起動なし・旧boot拒否・明示再開始後の送信/停止を通常サーバーで確認した。public wireとprivate保存の分離も実照会した。[実行ソース](evidence/t1-normal-api-probe.py) / [生ログ](evidence/t1-ordinary-native-api-v1.log) / [配布物記録](evidence/t1-normal-candidate.json)。これはT1の検証で、正式な別worktree GTK smokeの代替ではない。

通知返信を含むprotected input6件は、同じ保存済みlibtestをビルド終了後に `--test-threads=1` で実行し、23.440秒で全件成功。製品・試験source・実行体は変更していない。先の失敗は直列再実行で再現せず、並行負荷/タイミングの影響は候補だが因果を断定しない。元失敗を残し、製品修正や負対照として数えない。[直列生ログ](evidence/t1-legacy-protected-input-serial-v2.log)。

T1の異なるRust caseはdomain/protocol316（compile-fail doctest2を含む）+PTY56+専用統合4+operator17+HTTP operator14+storage11+owner16+protected input6 = **440件**、最終実行失敗0。同一caseの再実行は重複計上しない。fmt/diff check成功。全1818入力のbytes/mode、通常candidateとprobe sourceは実行前後一致。独立T1 taskcheck R1は0件で、その後の変更は試験fixture/診断改善のみ。T1を受け入れ、T2/T3は未受入のまま続行する。
