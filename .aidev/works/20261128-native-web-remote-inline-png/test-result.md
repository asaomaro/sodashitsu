# テスト結果 · 選択したSSH先の端末内PNG

## T2 局所の描画所有と購読

- `pnpm --dir web exec vitest run tests/client.test.ts tests/terminal.test.ts tests/protocol.test.ts`: 3files/226件成功。型検査もexit0。可視引継ぎ待ち中に次のcommitを受ける競合の既存unitを追加拡張後、client172件の単独実行exit0。新しい独立件数ではなく226件の同範囲で、重複加算しない。
- `pnpm --dir web exec playwright test --config playwright.inline-paint.config.ts`: 有効なPNGを持つ最終fixtureでDOM3件/exit0。実TerminalPaneとTerminalImagesのtile/現在所有・開始前とxterm待ち・旧apply・予定rAF、画像無し/置換/unmountのURL解放を観測。画像の実画素やPNGの完全なdecodeはT3で確認する。
- 4つのproduction guardを個別に外した負対照は全てexit1。固定版へ復元した各cmpは担当報告exit0、rootもTerminalPane/terminal-imagesを固定版と別々にcmpしてexit0。負対照時のfixtureはsignatureのみでtile/所有確認に限定し、その後有効70byte PNGへ訂正した正例3件が成功。guard経路の証拠と画像の画素検証を混同しない。
- raw・各個別exit・正確コマンド/復元の詳細: `.git/aidev-notification-fixtures/remote-inline-png-t2/{evidence.md,commands.txt,unit-final.log,client-handover.log,positive-valid-png.log,typecheck.log,negative-*.log}`。T2の独立static R1は指摘0。全Web/buildは後述の固定候補で成功。配布SSH、B停止はT3で確認する。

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

実Muxの2資産/64KiB超え・正常ACK・realmと別端末継続は初回binaryで成功。ACK timeoutケースだけ画像待機が失敗した。height=1画像の直後に改行がなく、シェルpromptが同じセルへ書くfixture条件を訂正し、後述の最終固定binaryで2件成功した。既存のセル/カーソル処理を製品bugとしない。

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

- 上記はT1時点の未完項目。最新では実SSH/実画素・B停止/再起動、固定commit外部起動、crossまで成功し、fresh finalを後続工程で確認する。
- T2のcurrent手渡しは通常・仮・受信中handoverと可視面引継ぎを確認。画像到着でフォーカスや入力を変えないこと、同run履歴と別対象の画像分離は配布ブラウザーで別に確認する。

## T1 最終固定server test binary

- 最終fixtureのrelease --locked build-v2 exit0、fmt-v2 --check exit0。保存binary `.git/aidev-notification-fixtures/remote-inline-png-t1/sodashitsu-server-test-v2` SHA256 `1067683ea4221363752e8089754caf7ec5042796a56a6f7c953e6087928e5ccc`（root再計算照合）。同binaryで新規実Mux/PT Y2件とも成功、3.24秒、ignored0。
- 初回binaryで既存 `inline_png_commit_preserves_text_at_frame_and_transaction_limits` と `actual_remote_ws_lease_fences_resize_and_returns_upgraded_io_permits_on_realm_close` 各1件成功。最終修正はtimeout fixtureへのCRLFのみでproductは同一なので引き継ぐ。T1関連の重複除外は4件。raw/個別exit/metadataは同dir、試験を全server1446件の成功とは呼ばない。
- 2つの実PNG資産のcommitが64KiB超/1MiB以内、画像フラグありのassets/文字、falseと省略時の文字のみ、旧run/別roleの拒否、ACK後の通常入力、非応答後のWSのみ回収と同じactor別pane、realm終了後の失効と別realm/pane・permit復帰を確認。B停止とAのブラウザーWS proxy全体・実画素はT3で確認する。
- 正例binaryと失敗したv1binary/rawは保存し、元のtest失敗を製品の画像機能不具合として数えない。T1独立staticR1=0、fixtureのCRLF修正を含む最終diffはcross/fresh finalへ渡す。

## T3 固定配布候補

- `pnpm --dir web test`: 53 files / 729 passed / 0 failed。T2の226件を含み、重複加算しない。
- `pnpm --dir web build`: 型検査を含みexit0。`cargo build --release --locked -p sodashitsu-server --bin soda`: exit0。
- 固定候補 `.git/aidev-notification-fixtures/remote-inline-png-t3-candidate/` にserver/CLI/全Webアセットと各SHA、raw・個別exit・metadataを保存。server SHA256 `bf63177e6e323d4a22937c528decdef486d9dfe15fdeba767a99374c07f55719`。製品sourceはT1 `3b916333` とその親T2 `4fa64019` に対応し、build中不変更。T3のfixture/文書とbuildアセットはT3コミットへまとめる。
- 履歴キーの根拠をrootがインストール済みxtermから直読: `web/node_modules/@xterm/xterm/src/common/input/Keyboard.ts:200-216` はShift+PageUp/Downを専用PAGE_UP/DOWNへ評価し、`src/browser/CoreBrowserTerminal.ts:1047-1050` は `scrollLines(rows - 1)` を行う。新しい履歴キー実装は追加していない。

## T3 初回ブラウザー試験の失敗

起動ボタンがdisabledのままDOMから消え、clickがtimeoutしたことを観測した。READY到達はこのラウンドでは未観測で、自動起動完了を確認したとは扱わない。起動状態の待機をtest側で修正し、同じ固定候補を再検証する。raw/exit/JSONは `.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote.{log,exit,json}`。初回error-contextは次回の出力先再生成で失われたため、以後round別 `--output` を使う。

```text
$ SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/remote-inline-png-t3-candidate/soda SODA_TEST_SODACTL_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/remote-inline-png-t3-candidate/sodactl PLAYWRIGHT_JSON_OUTPUT_FILE=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote.json pnpm --dir web exec playwright test --config playwright.machine.config.ts machine-terminal-inline-images.spec.ts --reporter=line,json

Running 1 test using 1 worker

(node:2351624) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/machine-terminal-inline-images.spec.ts:25:1 › remote PNG remains owned by its machine, run and actual SSH connection
  1) tests/machine-terminal-inline-images.spec.ts:25:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    TimeoutError: locator.click: Timeout 8000ms exceeded.
    Call log:
      - waiting for getByRole('button', { name: '起動', exact: true })
        - locator resolved to <button disabled data-v-cc58942e="">起動</button>
      - attempting click action
        - waiting for element to be visible, enabled and stable
        - element is not enabled
      - retrying click action
        - waiting for element to be visible, enabled and stable
        - element is not stable
      - retrying click action
        - waiting 20ms
        - waiting for element to be visible, enabled and stable
      - element was detached from the DOM, retrying


      73 |     const startIfStopped=async (marker:string)=>{
      74 |       const start=page.getByRole('button',{name:'起動',exact:true});
    > 75 |       if(await start.isVisible()) await start.click();
         |                                               ^
      76 |       await expect(output(page)).toContainText(marker);
      77 |     };
      78 |     const latestRun=()=>wires.flatMap(w=>w.received).filter(v=>v.event==='terminal_commit'&&v.pane_id===ready.pane).at(-1)?.run_id as string|undefined;
        at startIfStopped (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:75:47)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:94:21

    Error Context: test-results/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md


  1 failed
    tests/machine-terminal-inline-images.spec.ts:25:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

## T3 remote-r2 の失敗

同じ固定候補でAの実画素確認後、Bの起動/READY条件の待機がtimeout。error-contextにはINLINE_B_READYと再接続中・操作disabledがあり、表示文字とUI状態の双方を記録する。r3の簡易WSログではseq1/2と各ACKがある。送信paramsのdebug整形でinline_imagesを省略しているため、欠落フラグと推定しない。原因はこの時点で未確定。

```text

Running 1 test using 1 worker

(node:2353258) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/machine-terminal-inline-images.spec.ts:25:1 › remote PNG remains owned by its machine, run and actual SSH connection
  1) tests/machine-terminal-inline-images.spec.ts:25:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    Error: Timeout 8000ms exceeded while waiting on the predicate

      73 |     const startIfStopped=async (marker:string)=>{
      74 |       const start=page.getByRole('button',{name:'起動',exact:true});
    > 75 |       await expect.poll(async()=>await output(page).getByText(marker,{exact:false}).count() ? 'ready' : await start.isEnabled().catch(()=>false) ? 'start' : 'waiting').not.toBe('waiting');
         |                                                                                                                                                                             ^
      76 |       if(await start.isEnabled().catch(()=>false)) await start.click();
      77 |       await expect(output(page)).toContainText(marker);
      78 |     };
        at startIfStopped (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:75:173)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:95:27

    Error Context: test-results/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md


  1 failed
    tests/machine-terminal-inline-images.spec.ts:25:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

## T3 remote-r3 の失敗

同じ固定候補でAの実画素確認後、Bの起動/READY条件の待機がtimeout。error-contextにはINLINE_B_READYと再接続中・操作disabledがあり、表示文字とUI状態の双方を記録する。r3の簡易WSログではseq1/2と各ACKがある。送信paramsのdebug整形でinline_imagesを省略しているため、欠落フラグと推定しない。原因はこの時点で未確定。

```text

Running 1 test using 1 worker

(node:2355357) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/machine-terminal-inline-images.spec.ts:25:1 › remote PNG remains owned by its machine, run and actual SSH connection
tests/machine-terminal-inline-images.spec.ts:25:1 › remote PNG remains owned by its machine, run and actual SSH connection
{"wires":[{"path":"/api/v1/machine-channels/e3e93562-765b-4e8b-955f-33e3fa1e621d/ws","physical":"7958691a-793a-4a05-b878-cf1aed090b2e","sent":[{"method":"state_read"},{"method":"question_subscribe"},{"method":"notification_live_subscribe","params":{}},{"method":"notification_subscribe","params":{}},{"method":"pane_subscribe","params":{"pane_id":"023a2db3-ce0d-4ee4-bd51-6e8619bf6d34","run_id":"24a10e20-e252-4aa9-ac97-af52132f5ed1"}},{"method":"pane_ack","params":{"pane_id":"023a2db3-ce0d-4ee4-bd51-6e8619bf6d34","run_id":"24a10e20-e252-4aa9-ac97-af52132f5ed1","sequence":"1"}},{"method":"pane_ack","params":{"pane_id":"023a2db3-ce0d-4ee4-bd51-6e8619bf6d34","run_id":"24a10e20-e252-4aa9-ac97-af52132f5ed1","sequence":"2"}}],"received":[{"event":"welcome","graphics":false},{"graphics":false},{"graphics":false},{"graphics":false},{"graphics":false},{"graphics":false},{"event":"terminal_begin","run_id":"24a10e20-e252-4aa9-ac97-af52132f5ed1","sequence":"1","graphics":false},{"event":"terminal_rows","run_id":"24a10e20-e252-4aa9-ac97-af52132f5ed1","sequence":"1","graphics":false},{"event":"terminal_commit","error":null,"run_id":"24a10e20-e252-4aa9-ac97-af52132f5ed1","sequence":"1","graphics":false},{"event":"terminal_begin","run_id":"24a10e20-e252-4aa9-ac97-af52132f5ed1","sequence":"2","graphics":false},{"event":"terminal_rows","run_id":"24a10e20-e252-4aa9-ac97-af52132f5ed1","sequence":"2","graphics":false},{"event":"terminal_commit","error":null,"run_id":"24a10e20-e252-4aa9-ac97-af52132f5ed1","sequence":"2","graphics":false}]}]}

  1) tests/machine-terminal-inline-images.spec.ts:25:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    Error: Timeout 8000ms exceeded while waiting on the predicate

      73 |     const startIfStopped=async (marker:string)=>{
      74 |       const start=page.getByRole('button',{name:'起動',exact:true});
    > 75 |       await expect.poll(async()=>await output(page).getByText(marker,{exact:false}).count() ? 'ready' : await start.isEnabled().catch(()=>false) ? 'start' : 'waiting').not.toBe('waiting');
         |                                                                                                                                                                             ^
      76 |       if(await start.isEnabled().catch(()=>false)) await start.click();
      77 |       await expect(output(page)).toContainText(marker);
      78 |     };
        at startIfStopped (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:75:173)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:95:27

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r3-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md


  1 failed
    tests/machine-terminal-inline-images.spec.ts:25:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

## T3 remote-r4 の失敗

A復帰時に画面から消えた初回READYを要求した試験前提。Bの実画素とACKは成功し、配信app.jsの固定candidate一致も確認。 製品sourceは変更していない。各raw/JSON/trace/browser eventsは `.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/` に保持。

```text
  1) tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    Error: expect(received).not.toBe(expected) // Object.is equality

    Expected: not "waiting"

    Call Log:
    - Timeout 8000ms exceeded while waiting on the predicate

      81 |       const start=page.getByRole('button',{name:'起動',exact:true});
      82 |       const state=async()=>{const text=(await output(page).allTextContents()).join('');const buttons=await start.evaluateAll(items=>items.map(item=>!(item as HTMLButtonElement).disabled));return text.includes(marker)?'ready':buttons.includes(true)?'start':'waiting';};
    > 83 |       await expect.poll(state).not.toBe('waiting');
         |                                    ^
      84 |       if(await state()==='start') await start.click();
      85 |       await expect(output(page)).toContainText(marker);
      86 |     };
        at startIfStopped (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:83:36)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:113:11

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r4-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md

    attachment #2: trace (application/zip) ─────────────────────────────────────────────────────────
    ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r4-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip
    Usage:

        pnpm exec playwright show-trace ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r4-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip

    ────────────────────────────────────────────────────────────────────────────────────────────────


  1 failed
    tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

## T3 remote-r5 の失敗

A復帰後の位置assert失敗。既存markerと既存tileを新しい描画完了の代わりに待っていた可能性を、新しいcommitとACKの観測で切り分ける。 製品sourceは変更していない。各raw/JSON/trace/browser eventsは `.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/` に保持。

```text
  1) tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    Error: expect(received).toBeGreaterThan(expected)

    Expected: > 381
    Received:   381

      91 |       // The two-cell PNG begins at column three; infer cell width from its two-column tile.
      92 |       expect(Math.abs(tile.x-screen.x-tile.width)).toBeLessThan(2);
    > 93 |       expect(tile.y).toBeGreaterThan(screen.y);
         |                      ^
      94 |     };
      95 |     await page.goto(ready.url);
      96 |     await page.getByLabel('ログイントークン').fill(ready.token);
        at draw (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:93:22)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:111:46

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r5-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md

    attachment #2: trace (application/zip) ─────────────────────────────────────────────────────────
    ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r5-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip
    Usage:

        pnpm exec playwright show-trace ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r5-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip

    ────────────────────────────────────────────────────────────────────────────────────────────────


  1 failed
    tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

## T3 remote-r6 の失敗と描画先の照合

新しいcommitとACKを待っても先頭tileの固定row2期待が失敗した。browser frameのseq5ではnormal.history=3、旧asset1の行はindex1/2（履歴）、新asset2はindex4/5、IMAGE_Aの文字行はindex3。新画像は現在画面のrow2/3にあり、履歴viewportの旧tileを検査していた。この事実だけで画像欠損や製品不具合とは扱わない。試験では既存キーでライブ位置へ戻る前提を明示し、文字・現在画像・行順を照合する。

```text
  1) tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    Error: expect(received).toBeGreaterThan(expected)

    Expected: > 381
    Received:   381

       97 |       // The two-cell PNG begins at column three; infer cell width from its two-column tile.
       98 |       expect(Math.abs(tile.x-screen.x-tile.width)).toBeLessThan(2);
    >  99 |       expect(tile.y).toBeGreaterThan(screen.y);
          |                      ^
      100 |     };
      101 |     await page.goto(ready.url);
      102 |     await page.getByLabel('ログイントークン').fill(ready.token);
        at draw (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:99:22)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:117:46

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r6-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md

    attachment #2: trace (application/zip) ─────────────────────────────────────────────────────────
    ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r6-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip
    Usage:

        pnpm exec playwright show-trace ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r6-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip

    ────────────────────────────────────────────────────────────────────────────────────────────────


  1 failed
    tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

## T3 途中ログの解釈の訂正

- Playwrightの失敗後error-contextは、specのfinallyがfixtureへstopを送った後に採取されうる。従ってr2/r3等の「再接続中/disabled」は、その画面が記録された事実であり、assert失敗時点に接続障害があった証拠ではない。原因照合にはfinally前のcatch内のDOM・browser eventsと実フレームを使う。rootもこの順序をspecで直接確認した。
- r7はp前だけでなくp後にライブ復帰する前提が不足。r8は更新によるtile要素のdetach中のscreenshotで失敗。r9でも固定画像行のassertが失敗し、after-teardown画面を原因に使わず、旧/新画像を単調なfixture markerと行順から識別して継続確認する。r7〜r9のraw/exit/JSON/traceはround別に保存。以下は各失敗の生出力。

### remote-r7

```text
  1) tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    Error: expect(received).toBeGreaterThan(expected)

    Expected: > 381
    Received:   381

      105 |       // The two-cell PNG begins at column three; infer cell width from its two-column tile.
      106 |       expect(Math.abs(tile.x-screen.x-tile.width)).toBeLessThan(2);
    > 107 |       expect(tile.y).toBeGreaterThan(screen.y);
          |                      ^
      108 |     };
      109 |     await page.goto(ready.url);
      110 |     await page.getByLabel('ログイントークン').fill(ready.token);
        at draw (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:107:22)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:128:5

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r7-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md

    attachment #2: trace (application/zip) ─────────────────────────────────────────────────────────
    ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r7-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip
    Usage:

        pnpm exec playwright show-trace ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r7-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip

    ────────────────────────────────────────────────────────────────────────────────────────────────


  1 failed
    tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

### remote-r8

```text
  1) tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    Error: locator.screenshot: Element is not attached to the DOM
    Call log:
      - taking element screenshot
      - waiting for fonts to load...
      - fonts loaded
      - attempting scroll into view action
        - waiting for element to be stable


      14 | const tiles = (page:Page) => page.locator('.pane-surface:visible .terminal-image-tile');
      15 | async function pixel(page:Page, tile:Locator):Promise<number[]> {
    > 16 |   const bytes = (await tile.screenshot()).toString('base64');
         |                             ^
      17 |   return page.evaluate(async encoded => {
      18 |     const image = await createImageBitmap(new Blob([Uint8Array.from(atob(encoded), c => c.charCodeAt(0))], {type:'image/png'}));
      19 |     try { const canvas = document.createElement('canvas'); canvas.width=image.width; canvas.height=image.height;
        at pixel (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:16:29)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:104:29
        at draw (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:104:7)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:115:5

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r8-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md

    attachment #2: trace (application/zip) ─────────────────────────────────────────────────────────
    ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r8-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip
    Usage:

        pnpm exec playwright show-trace ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r8-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip

    ────────────────────────────────────────────────────────────────────────────────────────────────


  1 failed
    tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

### remote-r9

```text
  1) tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    Error: expect(received).toBeGreaterThan(expected)

    Expected: > 381
    Received:   381

      113 |       // The two-cell PNG begins at column three; infer cell width from its two-column tile.
      114 |       expect(Math.abs(tile.x-screen.x-tile.width)).toBeLessThan(2);
    > 115 |       expect(tile.y).toBeGreaterThan(screen.y);
          |                      ^
      116 |     };
      117 |     await page.goto(ready.url);
      118 |     await page.getByLabel('ログイントークン').fill(ready.token);
        at draw (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:115:22)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:136:5

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r9-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md

    attachment #2: trace (application/zip) ─────────────────────────────────────────────────────────
    ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r9-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip
    Usage:

        pnpm exec playwright show-trace ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r9-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip

    ────────────────────────────────────────────────────────────────────────────────────────────────


  1 failed
    tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

## T3 ローカル画像の関連回帰

固定candidateを使用した `terminal-inline-images.spec.ts` は3 passed / 0 failed、18.7秒、exit0。同run再購読・別run分離、第9画像後も8枚と通常入力の継続、履歴画像と文字の復帰を確認した。raw/個別exitは `.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/local.{log,exit}`。remoteの途中失敗をこの3件の成功と混同しない。

## T3 既存SSH端末試験の初回失敗

固定候補の `machine-workspace.spec.ts` は終盤の管理操作応答finished待ちで100秒timeout。現時点では退行と既存試験条件を切り分けていない。作業ブランチの試行を2回までに限り、再現時は保存済み旧候補と追跡済み別worktreeで比較する。raw/個別exit/JSON/traceは `.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/machine.*` とmachine-output。

```text

Running 1 test using 1 worker

(node:2387469) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/machine-workspace.spec.ts:31:1 › the served Vue workspace sends terminal input through the selected machine scope
  1) tests/machine-workspace.spec.ts:31:1 › the served Vue workspace sends terminal input through the selected machine scope 

    Test timeout of 100000ms exceeded.

    Error: Test timeout of 100000ms exceeded.

      703 |       const delivered = page.waitForResponse(response => response.url().endsWith('/api/v1/machines/operation'));
      704 |       releaseLookup();
    > 705 |       await (await delivered).finished();
          |                               ^
      706 |       await expect(name).toHaveValue('new draft while the old request settles');
      707 |       await expect(name).toBeFocused();
      708 |       await expect(pickerOpener).toHaveText(/private managed B updated/);
        at /workspaces/sodashiitsu-rust/web/tests/machine-workspace.spec.ts:705:31

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/machine-output/machine-workspace-the-serv-ffbee--the-selected-machine-scope/error-context.md

    attachment #2: trace (application/zip) ─────────────────────────────────────────────────────────
    ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/machine-output/machine-workspace-the-serv-ffbee--the-selected-machine-scope/trace.zip
    Usage:

        pnpm exec playwright show-trace ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/machine-output/machine-workspace-the-serv-ffbee--the-selected-machine-scope/trace.zip

    ────────────────────────────────────────────────────────────────────────────────────────────────


  1 failed
    tests/machine-workspace.spec.ts:31:1 › the served Vue workspace sends terminal input through the selected machine scope 

exit 1
```

## T3 remote-r10 の失敗

catch内のteardown前DOMと実フレームを保存。新文字IMAGE_A_2はviewport row0、新画像asset2のwire位置はcurrent row2/3だが先頭tileもviewport row0。r11は反映待ちを8秒まで置いても同じ差を確認。製品修正前に、保存済み取引を実NativeDisplay/xtermへ再生しwidget行数とnative historyを照合する。

```text
  1) tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    Error: expect(received).toBeGreaterThan(expected)

    Expected: > 381
    Received:   381

      115 |       // The two-cell PNG begins at column three; infer cell width from its two-column tile.
      116 |       expect(Math.abs(tile.x-screen.x-tile.width)).toBeLessThan(2);
    > 117 |       expect(tile.y).toBeGreaterThan(screen.y);
          |                      ^
      118 |     };
      119 |     await page.goto(ready.url);
      120 |     await page.getByLabel('ログイントークン').fill(ready.token);
        at draw (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:117:22)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:138:5

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r10-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md

    attachment #2: trace (application/zip) ─────────────────────────────────────────────────────────
    ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r10-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip
    Usage:

        pnpm exec playwright show-trace ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r10-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip

    ────────────────────────────────────────────────────────────────────────────────────────────────


  1 failed
    tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

## T3 remote-r11 の失敗

catch内のteardown前DOMと実フレームを保存。新文字IMAGE_A_2はviewport row0、新画像asset2のwire位置はcurrent row2/3だが先頭tileもviewport row0。r11は反映待ちを8秒まで置いても同じ差を確認。製品修正前に、保存済み取引を実NativeDisplay/xtermへ再生しwidget行数とnative historyを照合する。

```text
  1) tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    Error: expect(received).toBeGreaterThan(expected)

    Expected: > 0
    Received:   0

    Call Log:
    - Timeout 8000ms exceeded while waiting on the predicate

      114 |       const screen=page.locator('.pane-surface:visible .xterm-screen');
      115 |       // Wait for the accepted image's scheduled viewport redraw after xterm finishes scrolling.
    > 116 |       await expect.poll(async()=>{const s=await screen.boundingBox(),t=await tiles(page).first().boundingBox();return s&&t?t.y-s.y:0;}).toBeGreaterThan(0);
          |                                                                                                                                         ^
      117 |       const screenBox=(await screen.boundingBox())!,tile=(await tiles(page).first().boundingBox())!;
      118 |       // The two-cell PNG begins at column three; infer cell width from its two-column tile.
      119 |       expect(Math.abs(tile.x-screenBox.x-tile.width)).toBeLessThan(2);
        at draw (/workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:116:137)
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:140:5

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r11-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md

    attachment #2: trace (application/zip) ─────────────────────────────────────────────────────────
    ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r11-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip
    Usage:

        pnpm exec playwright show-trace ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-r11-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip

    ────────────────────────────────────────────────────────────────────────────────────────────────


  1 failed
    tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

## T3 既存SSH端末の再確認

同じ固定候補のmachine-workspace第2回は1 passed / 0 failed、36.3秒、exit0。初回の終盤timeoutはこの再試行では再現しなかった。原因を断定せず初回rawとtraceを残し、既存旧候補の追加試行は行わない。raw・個別exit・metadataは `.git/aidev-notification-fixtures/remote-inline-png-t3-regression/machine-r2.*`。重複除外では1件と数える。

## T2 D6の行対応修正と負対照

- NativeDisplayは、widgetが既存scrollback上限だけで行った後の履歴行数とnativeの確定を照合し、不一致の場合に再構築する。容量上限で自然に一致する先頭除去では差分描画を維持する。
- `pnpm --dir web exec vitest run tests/client.test.ts tests/terminal.test.ts tests/protocol.test.ts`: 3files / 229 passed（旧226を含み重複加算しない）。実保存seq4/5を現在TerminalModel→実headless xterm/NativeDisplayへ再生し履歴・文字行を照合。型検査exit0。
- `pnpm --dir web exec playwright test --config playwright.inline-paint.config.ts`: 4 passed。既存の所有/解放3件と、実xterm容量trim後に残る行・selection維持1件。先頭除去を毎回resetする性能/選択退行を防ぐ。
- productionへ加えた履歴一致guardだけを除いた負対照で、合成入力と実capture再生の2件が期待3/実4で失敗（exit1）。修正済みsourceへ復元cmp0、正例と関連229/DOM4を通過。rootもsourceを保存fixedとcmpしてexit0。修正source SHA256 `854aa26fa861b6fd5809b79ddb17db9daba66a9b7e4b0e5657810faef4fba730`。
- exact commands/raw/各exitは `.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/evidence.md` とterminal-*.log/.exit、trim-browser.log/.exit。全Web/build、新候補の実SSHは後続。

### D6 負対照の生出力

```text

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/terminal.test.ts (12 tests | 2 failed) 65ms
   × keeps native row positions after history is removed before the widget reaches its limit 7ms
   × replays the captured same-run image history trim with aligned widget rows 10ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 2 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/terminal.test.ts > keeps native row positions after history is removed before the widget reaches its limit
AssertionError: expected 4 to be 3 // Object.is equality

- Expected
+ Received

- 3
+ 4

 ❯ tests/terminal.test.ts:93:36
     91|   (next as {reset:boolean}).reset=false;
     92|   await display.apply(next);
     93|   expect(term.buffer.normal.baseY).toBe(next.header.normal.history);
       |                                    ^
     94|   expect([0,1,2,3,4].map(i=>line(term,i))).toEqual(['bb','cc','dd','ee…
     95|   expect(line(term,term.buffer.normal.baseY)).toBe('ee');

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/2]⎯

 FAIL  tests/terminal.test.ts > replays the captured same-run image history trim with aligned widget rows
AssertionError: expected 4 to be 3 // Object.is equality

- Expected
+ Received

- 3
+ 4

 ❯ tests/terminal.test.ts:120:38
    118|     const value=model.apply(event,bytes);if(!value)continue;
    119|     await display.apply(value);count++;
    120|     expect(term.buffer.normal.baseY).toBe(value.header.normal.history);
       |                                      ^
    121|     if(value.header.sequence==='5'){
    122|       const marker=value.header.normal.lines.findIndex(key=>value.rows…

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[2/2]⎯


 Test Files  1 failed (1)
      Tests  2 failed | 10 passed (12)
   Start at  20:52:07
   Duration  233ms (transform 44%, tests 41%, import 13%, worker 2%)


exit 1
```

## T3 D6修正後の固定配布候補v2

- source `87dfe282dfdbeed2a51350c94c2e98d2bff86b88` から、Web全53files/732 passed、型検査含むWebbuild0、release server build0。T2の229件を含むため加算しない。全assetコピー・hash/cmp0。
- `.git/aidev-notification-fixtures/remote-inline-png-t3-candidate-v2/` に新候補を保存し、旧候補を保持。soda SHA256 `39156f32083a0e320240d125b69e75c7b3a522acf72a9e7db1773c2d4c8c232d`、app.js SHA256 `2824c2fcd7927de4f38c3637531396eb6ef996ca16d24d548197b23b371d7f2a`（root再計算照合）、CLI `fb0ad03373351adb65859a8ea1ad770ae52f241720333d42ffb79f2b706df1da`。正確commands/raw/個別exit/metadataも同dir。
- T1のRust製品sourceは変えていないため固定release unit4件は引き継ぐ。旧候補で成功した既存8 browser casesは旧baselineとして残し、NativeDisplay修正後のv2で新remote一連操作と既存8件を検証する。

## v2 ローカル画像回帰の初回失敗

3件中2件成功、最初のcaseは画像の可視/opacityを確認した後のboundingBoxがnullとなりpointer操作前に失敗。TerminalImagesが描画時にtileを置換することを踏まえ、test側で現在tileの実寸を明示待機する。nullを成功にはしない。製品を変更せず、該当caseを修正後に再確認する。raw/JSON/個別exit/screenshotは `.git/aidev-notification-fixtures/remote-inline-png-t3-regression-v2/local-png.*` とlocal-png-output。

```text

Running 3 tests using 1 worker

(node:2413712) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/3] tests/terminal-inline-images.spec.ts:66:1 › painted PNG follows a committed PTY, survives same-run subscription and leaves no image in another run
  1) tests/terminal-inline-images.spec.ts:66:1 › painted PNG follows a committed PTY, survives same-run subscription and leaves no image in another run 

    TypeError: Cannot read properties of null (reading 'x')

      85 |   await expect(activePane(page).locator('.xterm-cursor').first()).toBeVisible();
      86 |   const box = (await tiles(page).first().boundingBox())!;
    > 87 |   await page.mouse.move(box.x + 1, box.y + box.height / 2);
         |                             ^
      88 |   await page.mouse.down();
      89 |   await page.mouse.move(box.x + box.width - 1, box.y + box.height / 2, { steps: 4 });
      90 |   await page.mouse.up();
        at /workspaces/sodashiitsu-rust/web/tests/terminal-inline-images.spec.ts:87:29

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    ../.git/aidev-notification-fixtures/remote-inline-png-t3-regression-v2/local-png-output/terminal-inline-images-pai-fa504-ves-no-image-in-another-run/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-regression-v2/local-png-output/terminal-inline-images-pai-fa504-ves-no-image-in-another-run/error-context.md


(node:2413966) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[2/3] tests/terminal-inline-images.spec.ts:128:1 › the ninth image leaves eight painted tiles and terminal input remains usable
[3/3] tests/terminal-inline-images.spec.ts:139:1 › scrollback brings image tiles back with their underlying text rows
  1 failed
    tests/terminal-inline-images.spec.ts:66:1 › painted PNG follows a committed PTY, survives same-run subscription and leaves no image in another run 
  2 passed (10.6s)

exit 1
```

## v2 遠隔履歴試験のfixture前提修正

A/Bの画像・scope・位置・選択・部分上書き/消去・代替画面まで成功後、履歴の画像2枚待ちが失敗。sがrow1からCRLFで画像row2へscroll文字を上書きしていた。seq11のgraphics全体は存在し、ALT側画像だけが残る一方、normal.linesに対応する画像行は0だった（担当の「graphics自体なし」という前報をrootがrawと照合して訂正）。sは画像より下のrow4へ移ってから出力するようtest fixtureだけ修正。py_compileと隔離実PTYはexit0、counter/色/ALT/画像上限を維持。

```text
  1) tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

    Error: expect(locator).toHaveCount(expected) failed

    Locator:  locator('.pane-surface:visible .terminal-image-tile')
    Expected: 2
    Received: 0
    Timeout:  8000ms

    Call log:
      - Expect "toHaveCount" locator('.pane-surface:visible .terminal-image-tile') with timeout 8000ms
      - waiting for locator('.pane-surface:visible .terminal-image-tile')
        20 × locator resolved to 0 elements
           - unexpected value "0"


      168 |     await input(page).click();
      169 |     for(let i=0;i<20 && !(await output(page).allTextContents()).join('').includes(ready.images.remoteMarker);i++) await input(page).press('Shift+PageUp');
    > 170 |     await expect(output(page)).toContainText(ready.images.remoteMarker);await expect(tiles(page)).toHaveCount(2);
          |                                                                                                   ^
      171 |     await expect.poll(()=>pixel(page,tiles(page).first()).catch(()=>[])).toEqual(ready.images.remoteRGBA);
      172 |     expect((await bar.boundingBox())!.y).toBeLessThan(liveThumb.y);
      173 |     for(let i=0;i<20 && !(await output(page).allTextContents()).join('').includes('SCROLL_END_B');i++) await input(page).press('Shift+PageDown');
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-inline-images.spec.ts:170:99

    Error Context: ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-v2-r1-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/error-context.md

    attachment #2: trace (application/zip) ─────────────────────────────────────────────────────────
    ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-v2-r1-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip
    Usage:

        pnpm exec playwright show-trace ../.git/aidev-notification-fixtures/remote-inline-png-t3-ui-runs/remote-v2-r1-output/machine-terminal-inline-im-b308c-n-and-actual-SSH-connection/trace.zip

    ────────────────────────────────────────────────────────────────────────────────────────────────


  1 failed
    tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection 

exit 1
```

## v2 遠隔操作の初回全通過と関連回帰

- `remote-v2-r2` は1 runner / 1 passed、約1.1分、exit0。A/B同UUIDの画像/文字/セル位置、他workspace、選択/部分上書き/消去、通常/代替/履歴、同run実入力、実SSH物理再接続、reload初回取引、invalid PNGとfresh runの第9画像、新run、Bの実停止/再起動、実commitを保留したfocus、外部要求0を通過。論理シナリオをrunner件数へ加算しない。
- SCROLL_ENDが可視でも末尾確定とは限らないため、入力前に既存live()でslider末尾を確認するtest前提を追加し、最終specを同candidateで確認中。productionや候補は変えない。
- v2既存回帰は8 unique成功: localPNG3（初回の成功2と座標の実寸待ちを修正後の該当1）、通常SSH端末1、通知3、固定agent窓1。後二者は共有描画current契約の引継ぎ・失効・同run入力・別窓の現在描画を確認。全有効case exit0、skip0。raw/各exit/JSON/metadataとsource/candidate対応は `.git/aidev-notification-fixtures/remote-inline-png-t3-regression-v2/summary.json` と各log。旧candidateの結果を重複加算しない。

## v2 最終specの配布実SSH確認

- 最終 `remote-v2-r3` は1 runner / 1 passed / 0 failed / 0 skipped、約1.1分、exit0。入力前のライブ位置確認を含む最終spec/fixtureを凍結。candidate/sourceは上記v2のまま、製品変更なし。r2の同じcaseと重複加算しない。
- `remote-v2-r3.{log,exit,json}`、`remote-v2-r3-output/*/trace.zip`、`browser-events-v2-r3.json` を同UI-runs dirへ保存。exact command・候補対応・AC別の論理操作とフレーム件数は `evidence.md`。
- ブラウザーが受けた接続とcommit/ACKから、同B/runの物理接続交代と、B実停止/再起動後の新scope/新runを別々に確認した。最終focus試験も元の実commitを保留して戻しており、偽の成功フレームではない。外部HTTP画像要求0。

## 受け入れ基準の最新判定

| 基準 | 判定と根拠 |
| --- | --- |
| AC1 | pass。配布v2実OpenSSH/PTY、同UUIDのA/Bを正規pickerで切替え、B実RGBAとrow2/column3を確認。 |
| AC2 | pass。上書き・消去・通常/代替・履歴キー、同run再購読/reload/実物理再接続、新runとB実restartを観測。 |
| AC3 | pass。T1実actor/誤run/role/ACK非応答/realm回収・別端末、T2の旧描画/current/rAF/Blobの負対照、v2の接続とrun交代。 |
| AC4 | pass。省略/false文字購読、画像付きcommitが64KiB超で有界中継、既存フレーム/取引の文字縮退、不正PNGと第9画像後の文字・実入力、外部画像要求0。 |
| AC5 | 配布v2と関連回帰はpass。外部固定commit起動とfresh finalは後続で完了させる。 |
| AC-I1 | pass。A/B/別workspaceの正規選択と画像分離、別runの画像0。 |
| AC-I2 | pass。現在の確定だけ採用し、通常/仮/handover/可視引継ぎと失効を局所回帰で確認。追加画像承認なし。 |
| AC-I3 | pass。既存ShiftPage履歴、末尾復帰、B同runへのiが1回の実入力と新しい受信文字になる。 |
| AC-I4 | pass。実commitを一時保留し操作ボタンへfocus、解放後に実画像を描いてもfocusを維持。 |
| AC-I5 | pass。画像上の実選択・部分上書き後のセル幅/画素・実wheel/履歴と同run入力。通常容量trimでは実xtermの選択維持も確認。 |

## 重複を除いた検証件数

現時点で合計749件: Rust関連4、全Web単体732、DOM4、配布E2E9（新remote1＋既存local3/machine1/通知3/固定agent窓1）。同caseの再試行や旧候補の成功、候補内で複数回行う操作は加算しない。実行過程の失敗は上記rawのまま保持し、749件を「一度も失敗がなかった」とは扱わない。Rust全serverや他OS全体の成功は主張しない。

## 起動確認（smoke）

固定T3コミット `6fbc42c3` を `/workspaces/sodashiitsu-rust-remote-inline-png-smoke-6fbc42c3` にdetachedでcheckoutし、v2固定server/CLIと同じ追跡済みWebアセットで起動。依存はrootのnode_modulesへのsymlinkだけを利用し、新しいRust targetや全体buildを作っていない。作業側で既に成功した単体テストを重複実行せず、実OpenSSHとChromiumの新remote一連操作を選ぶ。

`aidev smoke`の実行対象だけを一時configでこの外部worktreeの固定候補コマンドに選別し、finallyで正典config全bytesを復元、cmp/追跡diffともexit0。外部worktreeの追跡差分も0。作成したworktree・依存symlinkは保持する。選別前の全configとSHA、exact command、raw/exit/toolmetadataと復元証拠は `.git/aidev-notification-fixtures/remote-inline-png-final-smoke/`。恒久入口 `scripts/smoke --web-remote-inline-png` とconfig追加はT3コミットに含み、通常の再build検証に使える。今回の外部確認ではビルド済み候補を直接使い、その配信asset一致を確認した。

```text
$ ./scripts/aidev smoke
smoke: 20261128-native-web-remote-inline-png
$ cd /workspaces/sodashiitsu-rust-remote-inline-png-smoke-6fbc42c3 && env SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/remote-inline-png-t3-candidate-v2/soda SODA_TEST_SODACTL_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/remote-inline-png-t3-candidate-v2/sodactl node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config /workspaces/sodashiitsu-rust-remote-inline-png-smoke-6fbc42c3/web/playwright.machine.config.ts machine-terminal-inline-images.spec.ts --output /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/remote-inline-png-final-smoke/browser-output --reporter=line

Running 1 test using 1 worker

(node:2427311) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] web/tests/machine-terminal-inline-images.spec.ts:26:1 › remote PNG remains owned by its machine, run and actual SSH connection
  1 passed (1.0m)
smoke: pass (exit 0)

```

smoke GO、exit0、1 command/1 browser case。既存のremote1caseの再確認なので検証749件へ加算しない。AC5の固定commit外部起動はpass、fresh finalが残る。

## 最終判定と未検証の境界

AC1〜AC5・AC-I1〜I5をpassとする。固定コミット6fbc42c3の外部smokeはGO、fresh final R1はmust0/should0/nit0。重複を除く749件、skip0。D6をproduction負対照で修正し、最終v2の実SSH/配布と関連回帰を通過した。

このwork内に未解決の失敗・受入のskipはない。対象外のKitty/Sixel、独立TUI・専用窓の画像optin、他OS、正式な全製品性能比較は未検証として親の残範囲に維持する。稼働環境/実state/元repoと固定TSを変更していない。移行・互換codeは加えない。
