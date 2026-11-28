# テスト結果 · 選択したSSH先の端末内PNG

## T2 局所の描画所有と購読

- `pnpm --dir web exec vitest run tests/client.test.ts tests/terminal.test.ts tests/protocol.test.ts`: 3files/226件成功。型検査もexit0。可視引継ぎ待ち中に次のcommitを受ける競合の既存unitを追加拡張後、client172件の単独実行exit0。新しい独立件数ではなく226件の同範囲で、重複加算しない。
- `pnpm --dir web exec playwright test --config playwright.inline-paint.config.ts`: 有効なPNGを持つ最終fixtureでDOM3件/exit0。実TerminalPaneとTerminalImagesのtile/現在所有・開始前とxterm待ち・旧apply・予定rAF、画像無し/置換/unmountのURL解放を観測。画像の実画素やPNGの完全なdecodeはT3で確認する。
- 4つのproduction guardを個別に外した負対照は全てexit1。固定版へ復元した各cmpは担当報告exit0、rootもTerminalPane/terminal-imagesを固定版と別々にcmpしてexit0。負対照時のfixtureはsignatureのみでtile/所有確認に限定し、その後有効70byte PNGへ訂正した正例3件が成功。guard経路の証拠と画像の画素検証を混同しない。
- raw・各個別exit・正確コマンド/復元の詳細: `.git/aidev-notification-fixtures/remote-inline-png-t2/{evidence.md,commands.txt,unit-final.log,client-handover.log,positive-valid-png.log,typecheck.log,negative-*.log}`。T2の独立static R1は指摘0。全Web/build、配布SSH、B停止はまだ未完。

## 失敗の証跡（T2負対照）

### before

```text
    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 1
    Received: 0

```

### current

```text
    Error: expect(received).toBe(expected) // Object.is equality

    Expected: false
    Received: true

```

### old

```text
    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 1
    Received: 0

```

### frame

```text
    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 0
    Received: 1

```

## T1 初回fixtureの失敗

実Muxの2資産/64KiB超え・正常ACK・realmと別端末継続は初回binaryで成功。ACK timeoutケースだけ画像待機が失敗した。height=1画像の直後に改行がなく、シェルpromptが同じセルへ書くfixture条件を訂正して再build中。既存のセル/カーソル処理を製品bugとしない。source/test未実行を完了扱いせず、T1は正対照を確認するまで未チェック。

```text

running 2 tests
test runtime::bridge::service_tests::inline_png::inline_png_actual_mux_pty_optin_ack_and_realm_lifetime ... ok

thread 'runtime::bridge::service_tests::inline_png::inline_png_actual_mux_ack_timeout_releases_only_its_socket' (2319367) panicked at crates/server/src/runtime/bridge/service_tests/inline_png.rs:120:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::bridge::service_tests::inline_png::inline_png_actual_mux_ack_timeout_releases_only_its_socket ... FAILED

failures:

failures:
    runtime::bridge::service_tests::inline_png::inline_png_actual_mux_ack_timeout_releases_only_its_socket

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 1444 filtered out; finished in 8.04s

```

## 未検証の穴

- T1最終固定binaryのACK timeout確認、T3の配布Web・実SSH/実画素・B停止/再起動、固定commit外部起動、cross/fresh finalは継続中。
- T2のcurrent手渡しは通常・仮・受信中handoverと可視面引継ぎを確認。画像到着でフォーカスや入力を変えないこと、同run履歴と別対象の画像分離は配布ブラウザーで別に確認する。

## T1 最終固定server test binary

- 最終fixtureのrelease --locked build-v2 exit0、fmt-v2 --check exit0。保存binary `.git/aidev-notification-fixtures/remote-inline-png-t1/sodashitsu-server-test-v2` SHA256 `1067683ea4221363752e8089754caf7ec5042796a56a6f7c953e6087928e5ccc`（root再計算照合）。同binaryで新規実Mux/PT Y2件とも成功、3.24秒、ignored0。
- 初回binaryで既存 `inline_png_commit_preserves_text_at_frame_and_transaction_limits` と `actual_remote_ws_lease_fences_resize_and_returns_upgraded_io_permits_on_realm_close` 各1件成功。最終修正はtimeout fixtureへのCRLFのみでproductは同一なので引き継ぐ。T1関連の重複除外は4件。raw/個別exit/metadataは同dir、試験を全server1446件の成功とは呼ばない。
- 2つの実PNG資産のcommitが64KiB超/1MiB以内、画像フラグありのassets/文字、falseと省略時の文字のみ、旧run/別roleの拒否、ACK後の通常入力、非応答後のWSのみ回収と同じactor別pane、realm終了後の失効と別realm/pane・permit復帰を確認。B停止とAのブラウザーWS proxy全体・実画素はT3で確認する。
- 正例binaryと失敗したv1binary/rawは保存し、元のtest失敗を製品の画像機能不具合として数えない。T1独立staticR1=0、fixtureのCRLF修正を含む最終diffはcross/fresh finalへ渡す。
