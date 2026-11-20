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
