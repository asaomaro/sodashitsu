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

## T2 初回compile

14.965秒、exit101。fixture closureのborrowとGTK key定数の参照がcompileを妨げた。[全生ログ](evidence/t2-desktop-native-tests-v1.log)。実行前後source freeze t2-integrated-v1の1819入力は一致。実行caseは0件で、負対照や製品実行の退行として数えない。修正後の実行で受入を判定する。

## T2 v2: 初回実行成功

`cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui` は24.020秒でlibrary44+GTK bin3 =47件成功、失敗0。操作票と接続、変更応答喪失後の新boot/Missing明示解除、同票Sent回復、readerのactor未確認での終了・確認後の再開とclose回収、known capacity拒否、草稿版の確定と引数を含む。freeze t2-integrated-v2は1819入力、manifest SHA `0cee1c3fa3e3b254506583d8767fd31a756f32a0ad9fdd14d25b4aa09acca436`、前後一致。実行体2本を不変保存した。独立R1の修正を含むが、T2受入は後述の未知返信の再検証とR2まで保留。

rootの一次読解で、一般errorを確定拒否に落とすと変更受付後の内部エラーも未実行と誤認し得ることを確認した。既知拒否を現在server categoryに絞り、未知/不正応答とunavailableは結果不明の照会へ進める。先の一般拒否分類の依頼をrootが訂正し、codeとfake WSを修正する。現時点で実失敗を捏造せず、同じcaseで旧条件の失敗を確認してから回帰証拠を記録する。

## T2 v3: 不確定応答を保留する

24.725秒、library45+GTK bin3=48件成功、失敗0。unavailable/未知code/null/不正code/余分なerror項目の5パターンを含むcaseで、確定拒否と混同せず同じ票を保持しget/receiptだけを出すことを確認。1819入力はfreeze t2-integrated-v3で前後一致、manifest SHA `a16833200db93361a28a20da7729566a0086b25d771e9a8ddacd464d6be35ee2`。R2に残ったUnavailable時のfocus intentを修正したv4へ引き継ぐ。

## T2 v4: 最終単体候補

23.064秒、library45+GTK bin4=49件成功、失敗0。focus intentの即時/待機/取消を追加した。同じ確認済み対象の作業中から入力可能への変化では送信由来のintentを保持し、ユーザーのfocus移動・非active・切断・対象交代・新操作で取り消す。1819入力のfreeze SHA `9cd500ebdc46da7c0720a5dd4dc56e48f27b75e1ebb29c5679c3fbb3b0e21f58`、前後一致。fixed library/GTK libtest2本を保存し、負対照後にも同じ正例を実行する。これは実GTK focusの代替ではなくT3で観測を引き継ぐ。

## T2 修正条件の負対照

固定v4の49件成功後、修正条件を一つだけ戻した対照を同じrelease/locked targetで再ビルド。未実装APIやcompile不成立ではなく、各caseの狙ったassertion失敗を確認した。試験ごとに全1819入力を不変アーカイブし、対照を終えると正例のbytes/modeへ戻してfreeze照合。同じ保存済みv4 libtestのSHA/modeを照合して該当caseを成功させてから次の対照へ進んだ。これはlibtestの負対照で、通常配布物のGTK観測と混同しない。

actorは未確認のactorを既存readerと同一視する旧条件、draftは旧connection番号一致条件を復元した。uncertainは旧一般errorの確定拒否への分類を、現在型のRejected(Invalid)として復元した（旧表示enumを追加していない）。3件とも同じ公開APIを備えたままで、成功・保留を判定する条件だけが異なる。focusの感度順と作業中の復帰はT3の実GTKで観測し、通常配布物を用いた対照を行う。

### actor

対照exit101（19.257秒）、同じ保存済み正例再実行exit0（4.977秒）。[全生ログ](evidence/t2-control-actor-t2-integrated-v4.log) / [正例再実行](evidence/t2-control-actor-t2-integrated-v4-fixed-replay.log) / [code・mode・binary照合](evidence/t2-control-actor-t2-integrated-v4-audit.json)。

```text
running 1 test

thread 'conversation::actions::tests::periodic_readiness_changes_keep_one_reader_and_stop_reclaims_it' (1820540) panicked at crates/desktop-assistant/src/conversation/actions.rs:950:9:
assertion `left == right` failed
  left: Conversation { lines: [Line { id: "1", role: Assistant, text: "old source", at: None }], more: false, partial: false }
 right: Waiting
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test conversation::actions::tests::periodic_readiness_changes_keep_one_reader_and_stop_reclaims_it ... FAILED

failures:

failures:
    conversation::actions::tests::periodic_readiness_changes_keep_one_reader_and_stop_reclaims_it

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 44 filtered out; finished in 3.68s
```

### draft

対照exit101（8.706秒）、同じ保存済み正例再実行exit0（0.003秒）。[全生ログ](evidence/t2-control-draft-t2-integrated-v4.log) / [正例再実行](evidence/t2-control-draft-t2-integrated-v4-fixed-replay.log) / [code・mode・binary照合](evidence/t2-control-draft-t2-integrated-v4-audit.json)。

```text
running 1 test

thread 'linux::conversation_window::tests::sent_receipt_waits_for_same_target_and_unchanged_draft_even_after_reconnect' (1821094) panicked at crates/desktop-assistant/src/linux/conversation_window.rs:741:9:
assertion failed: should_clear_draft(&progress, Some(&observed), Some(&target), 9)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test linux::conversation_window::tests::sent_receipt_waits_for_same_target_and_unchanged_draft_even_after_reconnect ... FAILED

failures:

failures:
    linux::conversation_window::tests::sent_receipt_waits_for_same_target_and_unchanged_draft_even_after_reconnect

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s
```

### uncertain

対照exit101（13.259秒）、同じ保存済み正例再実行exit0（7.599秒）。[全生ログ](evidence/t2-control-uncertain-t2-integrated-v4.log) / [正例再実行](evidence/t2-control-uncertain-t2-integrated-v4-fixed-replay.log) / [code・mode・binary照合](evidence/t2-control-uncertain-t2-integrated-v4-audit.json)。

```text
running 1 test

thread 'conversation::actions::tests::uncertain_errors_keep_original_operation_and_only_poll' (1821638) panicked at crates/desktop-assistant/src/conversation/actions.rs:667:13:
assertion `left == right` failed
  left: Rejected(Invalid)
 right: Unknown
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test conversation::actions::tests::uncertain_errors_keep_original_operation_and_only_poll ... FAILED

failures:

failures:
    conversation::actions::tests::uncertain_errors_keep_original_operation_and_only_poll

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 44 filtered out; finished in 0.33s
```

## T2 受入とT3への固定通常候補

通常版desktop(native-ui) build16.174秒、通常版server+CLI build232.956秒、fmt check8.099秒で成功。test-support無しの同じ候補3本を保存し、bytes/mode/SHAを照合した。server+CLIの依存構成が変わるため、その候補のserverでも専用APIの実PTY開始・送信・停止・再起動probeを実行し、9.779秒で成功。入力1819件と全通常バイナリは前後一致。[通常候補](evidence/t2-ordinary-candidate.json) / [probe生ログ](evidence/t2-ordinary-native-api.log)。

T2は最終49件、三つの狙ったunit負対照と同じ正例再実行、通常版build、fmt/diff検査を満たし受入。独立taskcheckはR1=2件、R2=1件を記録し修正済み。上限2回に従い、最後のfocus修正はT3の実GTK・crossと別コンテキストの独立最終reviewで判断する。T3ではこの通常候補を使って会話本文・キー操作・focus・取消・close・認証失効・結果不明を利用者の画面で判定し、focusの通常配布物対照も観測する。正式な外部worktree smokeは未実施であり、T3は未チェックのまま。

## T3 初回GTKとfocus診断

v1は5.378秒で試験のoutput import不足により停止。rootが1行修正したv2は13.374秒で、実native開始、正規hookによる二sourceの会話表示、日本語複数行の送信確定まで成功した後、`FOCUS_AFTER_SENT` が失敗した。[v1](evidence/t3-ordinary-gtk-v1.log) / [v2](evidence/t3-ordinary-gtk-v2.log)。v2の1820入力と通常3バイナリは実行前後一致。

製品/試験sourceと普通候補を変えず、別の隔離診断driverがManagementHandler.response_seenへ受動ログだけを追加。13.005秒で同じfocus assertionが失敗し、GET id5 Ready/actorあり→CHANGE id6 Pending→GET id7 Observing/actorなし→receipt id8 Pending→id9 Sent→GET id10以後Ready/actorありを観測した。AT-SPIは窓ACTIVE、編集入口SENSITIVE、hidden editorにFOCUSEDが残る。Sol mediumのread-only原因分析とも一致し、D7で受付時のfocus所有へ修正する。[診断](evidence/t3-gtk-focus-passive-diagnostic.log)。診断は正式pass・負対照ではない。T2のチェックをいったん戻し、修正・普通版の成功後に同じ最終試験で負対照を締める。

## D7修正の実GTK確認と通常配布物の対照

v5はRust49件が26.086秒で成功、普通GTK build12.999秒で成功。同じ通常server/CLIと新しい普通GTKを固定し、専用操作と既存固定run閲覧を全て含むwrapperが37.840秒で成功した。初回Sent、Unavailable→Ready、利用者が別focusへ移した場合、会話切替、複数行、取消と窓閉鎖、停止と再開始、2設定、結果照会、実server再起動後のMissing明示解除、非空の会話/草稿からのログアウトを実GTK/PTYで判定した。既存固定runのページ・旧source失効・再接続・run交代も成功。[普通版全生ログ](evidence/t3-ordinary-gtk-focus-v5.log)。

続けて、ビルド元を保存済みの旧普通GTK（23acea9a、source t2-integrated-v4）を同じserver/CLI・同じ試験に与え、13.439秒で `FOCUS_AFTER_SENT` が失敗した。API未実装やcompile失敗ではなく、送信済み表示の後、実窓ACTIVE・編集入口SENSITIVE・hidden editor FOCUSEDの観測に基づくassertion失敗。旧candidateとv5の製品入力差はGTKの1fileだけで、試験の変更2fileはそのまま両方へ与えた。1820入力と旧/修正済み通常3本のSHA/modeを再照合し、**同じ保存済み修正済み普通pair**でwrapperを37.594秒で再び全成功させた。対照でsourceの書換えやバイナリの差し替えはしていない。[旧普通版負対照](evidence/t3-normal-old-focus-negative.log) / [同じ修正版の再成功](evidence/t3-normal-focus-fixed-replay.log) / [照合記録](evidence/t3-normal-focus-control-audit.json) / [実行したharness source写し（監査用）](evidence/t3-focus-harness-source.py)。

```text
AssertionError: FOCUS_AFTER_SENT: expected focus on 本文を編集 after confirmed send
```

v5 freezeは1820入力、SHA `77b2449dfcd9dbd7ab40dc94ed6c33cbd3f7920c6c72b8bccbfd5271395f5fa1`、実行前後一致。D7のT2修正を再受入する。T3ではさらに新しい編集版の保持と、手入力介在で本文だけ書かれたPartialを実GTKへ加える。既存のfocus試験は期待値を変えず保持し、cross/正式別worktree smoke/fresh finalはこれから実施する。

## T3 結合検証の完了

普通candidate v5のまま拡張した全GTK wrapperは44.478秒で成功。追加caseは、送信中に新しい下書きを作っても元のSentで消えないことと、本文だけ書かれた時点の実手入力でEnterを抑止しPartialを表示することを、実GTK・実要求・PTY raw bytesで確認した。先の普通版focus対照と同じfocus関数10本と初期setupは不変（[照合](evidence/t3-expanded-focus-case-audit.json)）。追加Rustcaseを含むserver関連5件は450.006秒（build7分17秒、実行9.73秒）で全成功。既存4件の再実行を件数へ重複加算しない。[GTK全生ログ](evidence/t3-ordinary-gtk-expanded-v6.log) / [server全生ログ](evidence/t3-server-boundaries-v7.log)。

移動caseは3端末の専用runを実Hubの通常位相・保存処理で別tabへ移し、元座標のprivate binding、同run/PIDの生存、Changed/actorなし/操作票なし、移動前の票による旧Start/Send/Stopの無副作用、通常Stopの完全回収後だけ新規run/paneで再開始できることを確認した。4096 UTF-8 bytes（日本語+ASCII）は送信でき、4097 bytesとESCを含む本文はinvalid_requestで入力0増加・票未消費も確認した。

全1820入力はv7 freeze `30e769c57ad1188f3ed48f6300072c942399db87b3c63446ecf95c3442499eb4` で前後一致。普通candidateのbuild後に変わったものは追加GTK試験scriptとserverのcfg(test)配下boundaries.rsだけで、製品code入力と3バイナリのSHA/modeは不変（[照合](evidence/t3-v7-ordinary-source-audit.json)）。T1の440件に新server case1件とdesktop49件を合わせ、異なるRust caseは**490件**。GTKの二経路の検証は別に記録し、再実行やassertion数で水増ししない。

## 受け入れ基準ごとの判定（coding結合時点）

| 基準 | 判定と根拠 |
| --- | --- |
| AC1 | pass: fresh端末・明示開始・二つの端末の分離、重複操作、実切断復帰・再起動。registryと共通launchの枠もT1で検証。 |
| AC2 | pass: 正規CLI hookとCodex実recordから二sourceをGTK表示。保持した旧pageの失効、既存fixed-runの100件ページと更新・run交代も確認。 |
| AC3 | pass: 日本語/複数行のraw paste+Enter、誤ったrun/actor/revision拒否、承認待ち、実手入力介在のPartialと本文保持、同票照会と再送無し。 |
| AC4 | pass: 停止確認の取消/Escape・窓closeの変更0、通常PTYの継続、完全回収、新run/paneと旧pane保持、移動後の旧3操作の拒否。 |
| AC5 | pass: private現在保存とpublic分離・不正shape、票の期限/容量/失効boot、本文byte上限、実logout・通信cut・server再起動後のMissingと明示解除。 |
| AC-I1 | pass: GTKの明示ボタン/キーだけが変更を発行。取消とcloseに対応する変更要求は0。 |
| AC-I2 | pass: Pending中に新しいdraft版を実編集し、古いSentで消えず送信も増えない。Partialも草稿を保持する。 |
| AC-I3 | pass: 実X11のTab/Return/CtrlEnter/Escapeで開始・複数行・送信・停止確認を一巡。日本語本文はAT-SPI編集により実bufferへ入れた。IMEの検証とは区別する。 |
| AC-I4 | pass: 編集開始・取消・Sent、Unavailable→Ready、別focus保持、切断とauth失効をAT-SPIのfocus/SHOWING/SENSITIVEで判定。 |
| AC-I5 | pass: GTKのキーが余分なPTY入力にならず、別の通常paneで入出力が継続。raw bytesと独立端末のsentinelで照合。 |

## 未検証の穴・受入範囲

このworkの受入は隔離Linux・直接native ELFのClaude/Codex候補と、外部AIへ接続しない対話fixtureによる通常配布物の結合。実AIサービスでの応答内容、script/Node wrapper、Windows/macOS/追加Linux・WSLは受け入れていない。親台帳の別の未完了段階は変更しない。既存Node状態の初回移行や互換readerは実装していない。

正式な起動確認はこれから、コミット済み外部worktreeと同じ固定通常候補でaidev smokeを行う。新入口はscripts/smoke --desktop-conversation-actionsとして継続できる。全体既定smokeCommandsへ固定成果物パス/GUI環境を埋め込まず、workの正式検証では外部worktreeを実行する1行を一時選択して元configのbytes/modeへ戻す。既存固定runを含む同じwrapperを使い、入口を起動しない既定smokeだけで合格にはしない。

## 正式な起動確認（smoke）

コミット `f9f5d9d64a0f0b083d69b3e420a0e0ed17bcb217` の外部detached worktreeから、固定した通常release三成果物で実行。新しい専用GTKと従来の固定run閲覧が45.686秒で成功した。1820製品/試験入力、67のaidev runtime入力、HEAD、三成果物のSHA/modeは前後一致。選択したroot configは元のbytes/modeへ復元済み。[全生ログ](evidence/formal-external-smoke.log) / [照合記録](evidence/formal-external-smoke.json)。

最初のdriver起動はrootが誤って転記したHEADの事前assertionで終了し、smokeや設定変更へ到達していない。正しい実HEADで再実行した。製品失敗や負対照として数えない。

実行の生出力:

```text
smoke: 20261203-native-desktop-conversation-actions
$ cd /workspaces/sodashiitsu-rust-smoke-desktop-actions-f9f5d9d6 && ./scripts/smoke --desktop-conversation-actions
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-smok" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[24]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-smok" label="kernel")
dbus-daemon[24]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=33 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 52
ok dedicated GTK, native PTY input, session sources, focus, cancel, stop, restart and auth
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-smok" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.a11y.Bus'
dbus-daemon[18]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=3 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-smok" label="kernel")
dbus-daemon[18]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2]: [session uid=0 pid=2] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=29 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2]: [session uid=0 pid=2] Successfully activated service 'org.gtk.vfs.Daemon'
dbus-run-session: ignoring unknown child process 47
ok real GTK paged an isolated conversation, showed roles and literal text, and refreshed through a topology broadcast
ok a held page from the previous conversation never reappeared after the current source changed
ok reconnect requalified the exact run, and logout cleared the GTK conversation
ok close released a held read and kept the same PTY alive; a painted conversation cleared on run replacement
smoke: pass (exit 0)
```

全受け入れ基準を上表の範囲で満たす。Rustの異なるcaseは490成功、未解決失敗0。GUIの二経路は別記とし、再実行分は加算しない。外部AIサービス・他OS・script/Node wrapperは受入範囲外。

事前検査の失敗原文（smoke開始前）:

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/desktop-actions-primary/formal-smoke-driver.py", line 8, in <module>
    assert git_head(r)==head and git_head(w)==head
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
```
