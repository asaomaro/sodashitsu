# テスト結果 · 操作WSからのローカルWebプレビューヘルパー

## 実行したもの

候補 `af05008d` をソース作業ツリーから離れた `/tmp/soda-native-live-external-omw5fkrr/worktree` に固定した。外部作業ツリーで `cargo fmt -- --check`、`./scripts/smoke --preview-controller-local`、作業差分が0件の確認を実施した。

- Rustの実プレビュー検証193実行が成功。管理・PTY・上流を実プロセス化した独立試験1件、プロトコル28件、CLI65件、サーバー99件。
- 通常管理WSの新しい入口で、確認待受の実TCP、同一PCの直接開始と証明付きの開始、回収中の枠保持、実SSEとアプリWebSocket、別アプリ・PTYとの独立性を確認した。
- 配布CLIと実Chromiumでループバックの認可、HTTP POST、SSE、アプリWebSocketを確認した。Bの23ソケットを回収して別表示B2を維持し、実OpenSSH接続の切断後もAの表示が継続した。

## 受け入れ基準ごとの判定

- AC1 pass。実TCPのpeerと宛先・Host・Originの組を判定し、転送ヘッダー付きの通常WSは証明を要求した。認証の無い入口と閉じたスキーマ外の入力を拒否した。
- AC2 pass。確認とヘルパーの全体32件・WS単位2件と8件、予約時の30秒の等号、別所有の拒否、単回の証明、重複開始の同じ割当てを確認した。回収中に実待受が残っていても枠は返さず、回収後に同じ証明を使えた。
- AC3 pass。起動準備の公開前と実TCPの初回writeで旧成功を保留した。停止または表示取消を同じWSから受け付け、未送出フレームを送らないことを確認した。既に稼働している上流の停止・取消・元WS終了・ログアウトも実行し、SSE・アプリWSの切断と同じ待受への接続拒否、独立したWSと実PTYへの前後の入力を確認した。

## 失敗の証跡

固定リリースの検証では失敗が発生していない。公開候補の実TCP出力を保留中に同じWSから停止を受け取らない負対照では、次のエラーになった。ソースを復元して同じ実TCP試験を通した。原ログは `/tmp/soda-native-preview-controller-t4-physical-negative.log` と `/tmp/soda-native-preview-controller-t4-unwatch.log`。

```text
running 1 test
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::controller_ws::preview_controller_ws_reads_stop_while_the_first_physical_byte_is_blocked ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::controller_ws::preview_controller_ws_reads_stop_while_the_first_physical_byte_is_blocked stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::controller_ws::preview_controller_ws_reads_stop_while_the_first_physical_byte_is_blocked' (1100888) panicked at crates/server/src/runtime/panes/tests/preview_controller_ws.rs:299:6:
same-WS stop was not processed while physical output was blocked: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::controller_ws::preview_controller_ws_reads_stop_while_the_first_physical_byte_is_blocked

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1118 filtered out; finished in 0.94s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 起動確認

```text
smoke: 20261122-native-web-preview-controller-local
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --preview-controller-local

running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1119 filtered out; finished in 4.71s


running 28 tests
............................
test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 85 filtered out; finished in 0.01s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s


running 65 tests
.................................................................
test result: ok. 65 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s


running 101 tests
....................i.........i........................................................ 87/101
..............
test result: ok. 99 passed; 0 failed; 2 ignored; 0 measured; 1019 filtered out; finished in 8.99s

preview gateway smoke: Chromium authorization, POST, SSE, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 3 本)
```

## 未検証の穴

- 通常の `preview` フィルターに含まれる明示ignoreは2件。独立のローカル工程は冒頭で1件を実行した。残る `preview_fixture_backend` は後続の中継先ヘルパーを計測するときの操作器で、この候補の手動OpenSSHケースは配布バイナリを直接起動して検証した。
- 自動開始をVueの画面導線から選ぶ処理、別機器側の管理接続による自動開始、macOS・Windowsでの検証は後続に残る。

## 表示取消の物理write負対照

起動成功の最初のTCP書込みを保留し、同じWSから受けた表示取消を通常の待ち行列に戻すと、取消を受け付ける前に保留が続いて試験が失敗した。ソースを復元して同じ試験を再ビルドし、成功した。

```text
running 1 test
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::controller_ws::preview_controller_ws_reads_unwatch_while_the_first_physical_byte_is_blocked ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::controller_ws::preview_controller_ws_reads_unwatch_while_the_first_physical_byte_is_blocked stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::controller_ws::preview_controller_ws_reads_unwatch_while_the_first_physical_byte_is_blocked' (1158817) panicked at crates/server/src/runtime/panes/tests/preview_controller_ws.rs:312:6:
same-WS revocation was not processed while physical output was blocked: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::controller_ws::preview_controller_ws_reads_unwatch_while_the_first_physical_byte_is_blocked

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1119 filtered out; finished in 0.95s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## リリース再検証 R2

候補 `df65e4c0` は固定作業ツリーのRust196件と配布版の実Chromium・OpenSSH、起動確認3本を通過した。停止の所有確認、内部リース失効後の回収中の開始応答、重複Host・Originを含む実TCPの拒否を追加した。AC1〜3はpass。R2リリースに失敗は発生していない。

未確認の開始を停止の所有と見なす負対照

```text
running 1 test
test runtime::ws::preview::controller_screen::tests::preview_controller_ws_does_not_treat_an_unpolled_start_as_viewer_ownership ... FAILED

failures:

---- runtime::ws::preview::controller_screen::tests::preview_controller_ws_does_not_treat_an_unpolled_start_as_viewer_ownership stdout ----

thread 'runtime::ws::preview::controller_screen::tests::preview_controller_ws_does_not_treat_an_unpolled_start_as_viewer_ownership' (1178235) panicked at crates/server/src/runtime/ws/preview/controller_screen.rs:418:9:
assertion `left == right` failed
  left: Ok(())
 right: Err(NotFound)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::ws::preview::controller_screen::tests::preview_controller_ws_does_not_treat_an_unpolled_start_as_viewer_ownership

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1122 filtered out; finished in 0.09s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

内部リース・割当ての公開許可を外す負対照

```text
running 1 test
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_controller_cannot_publish_a_helper_with_a_revoked_internal_lease ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_controller_cannot_publish_a_helper_with_a_revoked_internal_lease stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_controller_cannot_publish_a_helper_with_a_revoked_internal_lease' (1178302) panicked at crates/server/src/runtime/panes/tests/preview_managed_local.rs:931:5:
a revoked helper lease published start success
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_controller_cannot_publish_a_helper_with_a_revoked_internal_lease

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1122 filtered out; finished in 0.72s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

両ファイルを `cmp` で元どおりと確認し、再ビルドして対象16件が通過した。復元後ログは `/tmp/soda-native-preview-controller-final-r1-restored.log`。

### 起動確認 R2

```text
smoke: 20261122-native-web-preview-controller-local
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --preview-controller-local

running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1122 filtered out; finished in 4.73s


running 28 tests
............................
test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 85 filtered out; finished in 0.02s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s


running 65 tests
.................................................................
test result: ok. 65 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s


running 104 tests
....................i..........i....................................................... 87/104
.................
test result: ok. 102 passed; 0 failed; 2 ignored; 0 measured; 1019 filtered out; finished in 9.29s

preview gateway smoke: Chromium authorization, POST, SSE, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 3 本)
```
