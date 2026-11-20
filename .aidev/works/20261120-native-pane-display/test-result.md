# 検証記録 · 実ペインの表示面

## T2 実PTYとローカルソケット

`python3 scripts/smoke_pane_invocation.py target/debug/soda target/debug/sodactl --pane-display` は一時データ領域で別サーバーを起動する。二つの実PTYで同名の面を作り、ファイルと標準入力から更新し、IDを維持して版が変わることを観測した。現在版を認証済みWebSocketで受信し、認証済みHTTPで本文を読み、ビューのreadyを確かめた。無効な資格・他ペイン・旧runを本文前に拒否し、4本の本文ソケットが開いていても現在の一覧は読めた。途中本文を元run停止後に完成させても表示は増えなかった。別接続で、サーバーが作成を確定して返した版をプロキシで記録してからCLI側の応答を切断した。CLIは `outcome_unknown` で終了し再送せず、一覧には確定した版だけが残った。

既存の表示サーバーテストは59件成功。停止済みrunの一覧と受付通知をソケットに書き込めないことを、実PTYとソケットの書込み準備済み状態を使う追加テストで確認した。

### 負対照 · 二段目のペインUUID拒否

隔離worktreeで二段目のペインUUID拒否だけを外し、サーバーとCLIをビルドし直して同じ実PTYスモークを実行した。対象のテストでは有効な自ペインのUUIDを明示している。ガードが無いと拒否応答が作成結果に変わったため、次の箇所で終了した。

```text
Traceback (most recent call last):
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_pane_invocation.py", line 811, in <module>
    run(Path(temporary), verify_reports, verify_children, verify_binding, verify_memory, verify_usage, verify_display)
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_pane_invocation.py", line 637, in run
    committed = display_setup(ws, a, arun, dirs[0], b, brun, dirs[1], a_scope)
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_pane_invocation.py", line 368, in display_setup
    assert json.loads(reader.readline(1025))['error']['code'] == 'invalid_request'
           ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~^^^^^^^^^
KeyError: 'error'
```

### 負対照 · 応答時のrunガード

隔離worktreeで物理ソケット書込み時のrunガードだけを外して追加テストを実行した。停止済みのrunへ編集中の一覧を送れてしまい、次の箇所で失敗した。両方の負対照を戻したあと、変更ファイルが本作業のファイルとバイト単位で一致することを確認した。

```text
running 1 test
test runtime::pane_invocation::display::tests::stopped_run_cannot_publish_its_already_prepared_socket_replies ... FAILED

failures:

---- runtime::pane_invocation::display::tests::stopped_run_cannot_publish_its_already_prepared_socket_replies stdout ----

thread 'runtime::pane_invocation::display::tests::stopped_run_cannot_publish_its_already_prepared_socket_replies' (4072793) panicked at crates/server/src/runtime/pane_invocation/display.rs:223:9:
assertion failed: !send_current(&out, &shared.displays, &author, &response,
            Instant::now() + DEADLINE).await
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::pane_invocation::display::tests::stopped_run_cannot_publish_its_already_prepared_socket_replies

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 900 filtered out; finished in 0.23s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T3 利用者操作・待機・版付きデータ

実PTYのCLIと通常認証の画面通信で、同じ版の操作の受信、待機だけを切ったあとの既読カーソルからの再開、1秒での期限、`set --wait` の最初の操作、スクリプト許可時の版付きJSONの受信を確認した。許可解除でスクリプト面が消え、解除前の操作データを読めず、同じ版の閉鎖情報を受け取った。Rustの試験で64行・64KiBの履歴、ペイン4本・全体32本の待機枠、および型付きwait要求の境界を検査した。

### 負対照 · 旧版への送信

隔離worktreeでサーバーが送信先のID・版を照合する処理だけを外してビルドし直した。旧版を渡した要求が新版に1件入って次の箇所で失敗した。照合を戻し、本作業とバイト単位で一致することを確認した。

```text
Traceback (most recent call last):
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_pane_invocation.py", line 920, in <module>
    run(Path(temporary), verify_reports, verify_children, verify_binding, verify_memory, verify_usage, verify_display)
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_pane_invocation.py", line 759, in run
    display_interactions(ws, viewer, subscribed['result']['subscription'],
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_pane_invocation.py", line 507, in display_interactions
    assert error == {'version': 1, 'error': {'code': 'not_found'}}, error
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: {'result': {'queued': 1}, 'version': 1}
```

## T4 配布Vueと実CLI

隔離worktreeでVueをビルドし、Linux配布バイナリに実際に含まれたJSとビルド結果を比較して起動した。実PTYから起動したCLIの面を、ブラウザーのiframeの見出し・強調・フォーム・本文で照合した。旧接続の終了と新しい購読の現在版をブラウザーの通信から確認し、その版のクリック・閉鎖・TTLをCLIで受け取った。設定画面でのスクリプトの許可・解除、iframeの正確な整数、次のJSONの配送待ちを作った状態からの解除、端末の終了、別作者との同名競合も検査した。実PTYの `events` で開始位置と次の操作を観測し、SIGINTで正常終了した。

### 負対照 · 実画面の最終配信資格

配信の最終資格ガードだけを外し、登録済みの実接続を最初の検査後に失効する試験を隔離worktreeで再ビルドした。失効した画面へのtransport受付が成立して失敗した。資格ガードを戻し、本作業とバイト単位で一致することを確認した。

```text
running 1 test
test runtime::displays::delivery::pane_tests::revoked_real_view_cannot_accept_pane_metadata_after_earlier_grant_check ... FAILED

failures:

---- runtime::displays::delivery::pane_tests::revoked_real_view_cannot_accept_pane_metadata_after_earlier_grant_check stdout ----

thread 'runtime::displays::delivery::pane_tests::revoked_real_view_cannot_accept_pane_metadata_after_earlier_grant_check' (4131608) panicked at crates/server/src/runtime/displays/delivery.rs:548:9:
assertion `left == right` failed
  left: Ok(true)
 right: Err(Unauthorized)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::displays::delivery::pane_tests::revoked_real_view_cannot_accept_pane_metadata_after_earlier_grant_check

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 903 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 失敗の証跡

初回の隔離releaseスモークはサーバー試験の途中でaidevの420秒に達した。失敗した試験は出ていないが合格には扱わない。初回ビルド結果を保持した隔離worktreeの実行だけ720秒を確保し、同じコミットと手順で再検証する。

```text
running 904 tests
....................................................................................... 87/904
....................................................................................... 174/904
....................................................................................... 261/904
....................................................................................... 348/904
........................................................................ii............. 435/904
....................................................................................... 522/904
..................................................ii.......i...i...i...i............... 609/904
....................................................................................... 696/904
....................................................................................... 783/904
.........note: 420 秒で打ち切りました（smokeTimeoutSec）。**終了するコマンド**を書くこと
smoke: fail (exit 124)
```

## 受け入れ基準ごとの判定

| 基準 | 結果 | 観測 |
| --- | --- | --- |
| AC1 | 合格 | 実PTYのCLIで静的text・Markdown・HTML、設定で許可したscript-html、panel・bandを作成。配布Vueのiframeと版付きメタデータ、ファイル・パイプのCLI結果を確認 |
| AC2 | 合格 | 二つの実ペインの同名は独立。同じペインでNode拡張の予約名に対する作成は競合。無資格・他ペイン・旧runの本文前の拒否、元run終了、次のrunで旧操作が届かないことを確認 |
| AC3 | 合格 | 配布Vueのクリックとフォーム値、TCPの再接続、CLIだけのwait切断とカーソル、閉鎖・TTL、受理後の応答切断、旧版send拒否、スクリプト設定と実iframe、保留データの消失を確認 |
| AC4 | 合格 | 本文・同一ペイン、待機・履歴の上限、現行スクリプトの明示許可と解除、既存のRust・Node拡張を確認 |

## 起動確認

隔離したコミット `bff202d7` で `aidev smoke` を実行した。対象は `./scripts/smoke --pane-display`。追跡済みのビルド成果物と再生成したVue資産は一致した。初回時間切れ後の再実行では、隔離専用の720秒の枠を使用した。Linux以外の実機は親T11。サーバー試験の8件は個別の外部fixtureで起動する既存の `ignored` であり、この作業の新規試験はすべて実行した。

```text
smoke: 20261120-native-pane-display
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --pane-display
$ vitest run

 RUN  v5.0.1 /tmp/soda-native-live-external-omw5fkrr/worktree/web


 Test Files  36 passed (36)
      Tests  533 passed (533)
   Start at  03:24:34
   Duration  3.42s (transform 51%, tests 33%, import 15%, worker 1%)

  Transform  transforming modules took 13.27s · 51% of tracked time, re-done on every run
             persist transforms across runs with fsModuleCache: true
             learn more: https://vitest.dev/guide/improving-performance#caching-between-reruns

$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
vite v8.3.0 building client environment for production...
transforming...
✓ 105 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   26.53 kB │ gzip:   6.00 kB
dist/assets/app.js   764.58 kB │ gzip: 215.61 kB

[plugin builtin:vite-reporter]
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions.codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 829ms

running 49 tests
.................................................
test result: ok. 49 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s


running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 51 tests
...................................................
test result: ok. 51 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s


running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.01s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s


running 11 tests
...........
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.27s


running 12 tests
............
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.01s


running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 12 tests
............
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 12 tests
............
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

all doctests ran in 1.11s; merged doctests compilation took 1.07s

running 904 tests
....................................................................................... 87/904
....................................................................................... 174/904
....................................................................................... 261/904
....................................................................................... 348/904
........................................................................ii............. 435/904
....................................................................................... 522/904
..................................................ii.......i...i...i...i............... 609/904
....................................................................................... 696/904
....................................................................................... 783/904
....................................................................................... 870/904
..................................
test result: ok. 896 passed; 0 failed; 8 ignored; 0 measured; 0 filtered out; finished in 213.52s


running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s

native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native pane display smoke passed: real CLI/PTys, two owners, renderer metadata, body admission, stale run and lost receipt
display example rust: actual stdio/SDK calls, current target, action/send/close passed (fake peer)
display example node: actual stdio/SDK calls, current target, action/send/close passed (fake peer)

Running 5 tests using 1 worker

(node:5927) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/5] tests/display-browser.spec.ts:25:44 › actual Rust SDK drives current static/script Vue, exact integers, reconnect, policy and closure
[2/5] tests/display-browser.spec.ts:25:44 › actual Node SDK drives current static/script Vue, exact integers, reconnect, policy and closure
[3/5] tests/display-browser.spec.ts:48:1 › global script policy never substitutes for the actual extension allow
[4/5] tests/pane-display.spec.ts:51:1 › the served Vue uses the current local display version for actions, reconnect, close and expiry
[5/5] tests/pane-display.spec.ts:174:1 › the normal display settings control script data in a real iframe alongside a static local display
  5 passed (1.0m)
smoke: pass (exit 0)
```

## 最終レビューの再検証

実PTYと登録済み画面を使い、featuresとsetが画面資格を照合する時点では元runのガードをまだ保持していないことを検査した。隔離worktreeで画面の件数計算だけをrunガード内に戻してビルドすると次の通り失敗した。修正を戻し、本作業のファイルと一致することを確認した。

```text
running 1 test
test runtime::displays::pane_author::tests::pane_commands_check_real_renderer_grants_before_taking_the_run_gate ... FAILED

failures:

---- runtime::displays::pane_author::tests::pane_commands_check_real_renderer_grants_before_taking_the_run_gate stdout ----

thread 'runtime::displays::pane_author::tests::pane_commands_check_real_renderer_grants_before_taking_the_run_gate' (20927) panicked at crates/server/src/runtime/displays/pane_author.rs:489:21:
renderer grant checked with the PTY gate held
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::displays::pane_author::tests::pane_commands_check_real_renderer_grants_before_taking_the_run_gate

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 904 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

名前が `--all` の面を作り、 `close -- --all` でその面だけを閉じた後、同名の閉鎖を `wait` で取得する。修正前の配布CLIと同じ実PTYスモークでは入力エラーになった。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_pane_invocation.py", line 970, in <module>
    run(Path(temporary), verify_reports, verify_children, verify_binding, verify_memory, verify_usage, verify_display)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_pane_invocation.py", line 794, in run
    committed = display_setup(ws, a, arun, dirs[0], b, brun, dirs[1], a_scope)
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_pane_invocation.py", line 365, in display_setup
    assert cli('close', '--', '--all')['closed'] == ['--all']
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_pane_invocation.py", line 348, in cli
    return display_cli(ws, pane, run, directory, *args, **options)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_pane_invocation.py", line 342, in display_cli
    assert result['code'] == expected and result['generic_auth_absent'], result
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: {'code': 2, 'out': '', 'err': '{"error":{"message":"Usage: sodactl display --features | list | close NAME | close --all\\n       sodactl display send NAME [--json JSON]\\n       sodactl display wait [NAME] [--after CURSOR] [--timeout-ms N]\\n       sodactl display events [NAME ...] [--after CURSOR]\\n       sodactl display set NAME [--kind panel|band] [--format text|markdown|html|script-html]\\n                           [--text TEXT | --file PATH] [--title TITLE] [--size N] [--ttl-ms N] [--collapsed] [--wait [--timeout-ms N]]","name":"InputError"}}\n', 'generic_auth_absent': True}
```

### 最終レビュー修正を含めた隔離起動確認

コミット `819619a5` で `aidev smoke` の `--pane-display` を再実行した。先頭ハイフンを持つ表示名の選択と画面資格の取得順を含む。Vue単体533件、Rustのプロトコル・CLI・表示コア、サーバー897件と統合7件、実PTY、ブラウザー5件が通過した。

```text
running 905 tests
....................................................................................... 87/905
....................................................................................... 174/905
....................................................................................... 261/905
....................................................................................... 348/905
.........................................................................ii............ 435/905
....................................................................................... 522/905
...................................................ii.......i...i...i...i.............. 609/905
....................................................................................... 696/905
....................................................................................... 783/905
....................................................................................... 870/905
...................................
test result: ok. 897 passed; 0 failed; 8 ignored; 0 measured; 0 filtered out; finished in 214.69s


running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s

native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native pane display smoke passed: real CLI/PTys, two owners, renderer metadata, body admission, stale run and lost receipt
display example rust: actual stdio/SDK calls, current target, action/send/close passed (fake peer)
display example node: actual stdio/SDK calls, current target, action/send/close passed (fake peer)

Running 5 tests using 1 worker

(node:54199) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/5] tests/display-browser.spec.ts:25:44 › actual Rust SDK drives current static/script Vue, exact integers, reconnect, policy and closure
[2/5] tests/display-browser.spec.ts:25:44 › actual Node SDK drives current static/script Vue, exact integers, reconnect, policy and closure
[3/5] tests/display-browser.spec.ts:48:1 › global script policy never substitutes for the actual extension allow
[4/5] tests/pane-display.spec.ts:51:1 › the served Vue uses the current local display version for actions, reconnect, close and expiry
[5/5] tests/pane-display.spec.ts:174:1 › the normal display settings control script data in a real iframe alongside a static local display
  5 passed (1.0m)
smoke: pass (exit 0)
```
