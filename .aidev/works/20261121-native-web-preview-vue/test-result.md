# テスト結果 · Vueから手動ヘルパーのWebプレビューを開く

## 実行したもの

- `./scripts/smoke --preview-vue`。プロトコル、CLI、サーバープレビュー、HTMLとフレームのCSP、実Chromium・OpenSSHのゲートウェイと配布Vue。
- 別worktreeの `d6902822` をreleaseで再検証した。プロトコル22件、CLI91件、サーバープレビュー62件、配布アセット5件、機器WS8件。サーバープレビューの通常実行で除外された物理送出用fixture 1件は、実OpenSSH試験が別プロセスとして起動した。
- 配布Vueの型検査、Vitest 554件、書式検査が通過した。共有した試験専用WSデコーダーはハンドオフの補助試験11件を通過した。

## 受け入れ基準

- AC1。管理ページの実操作で、許可・候補登録・候補一覧・`preview_prepare` を通し、同じWSの表示元と候補世代を使用した。Client試験で別の依頼ID、別ポート、外部Origin、クエリ、余分なキー、期限の等号を拒んだ。管理HTMLだけがループバックをiframeとして許可する。
- AC2。認可204の後で実アプリ本文を保留し、受理が出ないことを確認した。現行502の後で別iframeが認可済みのブートストラップから異なるUUIDで成功しても、現行UUIDはfalseで受理されない。別Window・別Originの信号でも読み取り要求は出ない。空の200に埋込みを拒むCSPがある場合、Chromiumの拒否から製品の失敗表示まで、読取り未確認、受理なし、iframeと同じ表示依頼の回収を確認した。管理画面のOriginを指定したCSPでは実アプリ200とDOMおよび同じ管理WSの同じ依頼の `read:true` を観測してから、受理を一件だけ送った。
- AC3。準備中の取消と受理後の閉鎖を各RPCで観測した。非表示と再表示の間も、同じiframeと同じ上流アプリWSでエコーを継続した。実PTYから登録候補を停止し、連続でペインを選び直しながら、退役したiframeとアプリWSの回収を確認した。古い物理epochの実応答は、新接続の依頼に影響しなかった。
- AC4。Chromiumの管理Originのアドレス空間をpublicに設定した上で、ブラウザー本体のループバック権限を許可／拒否した。拒否では権限案内を表示し、認可POST・上流接続・受理のいずれも発生しなかった。実OpenSSHをBだけ切り、Bのiframeと上流を回収し、Aの同じアプリ接続・ブラウザーの管理WS・端末pane/runを維持した。Bの `read:true` をSoda側の物理書出し直前に保留した試験でも、SSH切断後に旧応答がAへ届かなかった。

## 失敗の証跡

[タスク点検ログ](review.md)に、修正前の本文終端、WSでのRefererの除去、報告確認前のキュー回収、選択切替時のタイマーの負対照を記録した。

共有デコーダーの補助試験の初回は `project-change` 後のSSH fixture終了で失敗した。修正前・修正後の同ケースはいずれも単独で通過し、現行の全11ケースも再実行で通過した。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_handoff.py", line 364, in <module>
    interrupted(cli, backend, selected)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_handoff.py", line 349, in interrupted
    stop_servers(pair, backend)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_import.py", line 281, in stop_servers
    assert not pair.peer.errors
           ^^^^^^^^^^^^^^^^^^^^
AssertionError
```

最終レビューで、埋込みが拒否された空のHTTP 200を誤って受理した。旧リリース用バイナリの独立Chromium観測。

```text
{'ok': True, 'appLoaded': 0, 'chromeErrorDocument': True, 'appResponse': True, 'accepted': True, 'read': True, 'navigation': [['/.soda-preview/bootstrap', 200], ['/.soda-preview/authorize', 204], ['/.soda-preview/authorize', 'net::ERR_ABORTED'], ['/', 200], ['/', 'net::ERR_BLOCKED_BY_RESPONSE']], 'failures': [], 'reading': 2, 'frame': ['error']}
```

埋込ポリシーの確認だけを外したゲートウェイ回帰試験。

```text
running 1 test
test web_preview::gateway::transport::tests::only_a_completed_current_iframe_navigation_reports_its_opaque_id ... FAILED

failures:

---- web_preview::gateway::transport::tests::only_a_completed_current_iframe_navigation_reports_its_opaque_id stdout ----

thread 'web_preview::gateway::transport::tests::only_a_completed_current_iframe_navigation_reports_its_opaque_id' (305821) panicked at crates/sodactl/src/web_preview/gateway/transport/tests.rs:495:13:
wrong response proved /denied-document
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    web_preview::gateway::transport::tests::only_a_completed_current_iframe_navigation_reports_its_opaque_id

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 90 filtered out; finished in 0.60s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

## 起動確認（smoke） R1

```text
smoke: 20261121-native-web-preview-vue
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --preview-vue

running 22 tests
......................
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s


running 89 tests
....................................................................................... 87/89
..
test result: ok. 89 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.60s


running 63 tests
.................i.............................................
test result: ok. 62 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 4.03s


running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 1073 filtered out; finished in 0.00s

preview readiness smoke: completed B read held before the physical write and withheld after the SSH cut, A stays live
preview gateway smoke: Chromium authorization, POST, SSE, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
preview Vue smoke: bound DOM and WS, denied loopback, abort, hidden view keeps its socket until revoked, real B SSH cut leaves browser A and its PTY live
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --lib runtime::machines::proxy::websocket -- --test-threads=4

running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1070 filtered out; finished in 0.42s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && pnpm --dir web typecheck
$ vue-tsc --noEmit
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && pnpm --dir web test
$ vitest run

 RUN  v5.0.1 /tmp/soda-native-live-external-omw5fkrr/worktree/web


 Test Files  36 passed (36)
      Tests  554 passed (554)
   Start at  06:24:53
   Duration  3.55s (transform 56%, tests 28%, import 15%, worker 1%)

  Transform  transforming modules took 17.36s · 56% of tracked time, re-done on every run
             persist transforms across runs with fsModuleCache: true
             learn more: https://vitest.dev/guide/improving-performance#caching-between-reruns

$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 6 本)
```

## 起動確認（smoke） R2

```text
smoke: 20261121-native-web-preview-vue
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --preview-vue

running 22 tests
......................
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s


running 91 tests
....................................................................................... 87/91
....
test result: ok. 91 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.58s


running 63 tests
.................i.............................................
test result: ok. 62 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 4.00s


running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 1073 filtered out; finished in 0.00s

preview readiness smoke: completed B read held before the physical write and withheld after the SSH cut, A stays live
preview gateway smoke: Chromium authorization, POST, SSE, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
preview Vue smoke: bound DOM and WS, denied loopback, abort, hidden view keeps its socket until revoked, real B SSH cut leaves browser A and its PTY live
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --lib runtime::machines::proxy::websocket -- --test-threads=4

running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1070 filtered out; finished in 0.43s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && pnpm --dir web typecheck
$ vue-tsc --noEmit
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && pnpm --dir web test
$ vitest run

 RUN  v5.0.1 /tmp/soda-native-live-external-omw5fkrr/worktree/web


 Test Files  36 passed (36)
      Tests  554 passed (554)
   Start at  06:33:56
   Duration  3.32s (transform 52%, tests 33%, import 14%, worker 1%)

  Transform  transforming modules took 13.13s · 52% of tracked time, re-done on every run
             persist transforms across runs with fsModuleCache: true
             learn more: https://vitest.dev/guide/improving-performance#caching-between-reruns

$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 6 本)
```

## 起動確認（smoke） R3

```text
smoke: 20261121-native-web-preview-vue
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --preview-vue

running 22 tests
......................
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s


running 91 tests
....................................................................................... 87/91
....
test result: ok. 91 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.55s


running 63 tests
.................i.............................................
test result: ok. 62 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 3.96s


running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 1073 filtered out; finished in 0.00s

preview readiness smoke: completed B read held before the physical write and withheld after the SSH cut, A stays live
preview gateway smoke: Chromium authorization, POST, SSE, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
preview Vue smoke: bound DOM and WS, denied loopback, abort, hidden view keeps its socket until revoked, real B SSH cut leaves browser A and its PTY live
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --lib runtime::machines::proxy::websocket -- --test-threads=4

running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1070 filtered out; finished in 0.43s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && pnpm --dir web typecheck
$ vue-tsc --noEmit
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && pnpm --dir web test
$ vitest run

 RUN  v5.0.1 /tmp/soda-native-live-external-omw5fkrr/worktree/web


 Test Files  36 passed (36)
      Tests  554 passed (554)
   Start at  06:37:25
   Duration  3.33s (transform 52%, tests 31%, import 16%, worker 1%)

  Transform  transforming modules took 13.29s · 52% of tracked time, re-done on every run
             persist transforms across runs with fsModuleCache: true
             learn more: https://vitest.dev/guide/improving-performance#caching-between-reruns

$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 6 本)
```

## 未検証の穴

- ブラウザー試験はChromiumとLinuxのOpenSSHを用いた。Safari・Firefox・他OSでのブラウザー動作は今回の実測範囲外。
- この作業は手動ヘルパーでのVueの開閉まで。実PTYからの表示依頼とヘルパーの自動起動は後続。移行全体のPSS・CPU比較は別の受け入れ項目に残る。
