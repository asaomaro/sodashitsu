# 検証記録

## T1: 型と共有保存

- `/home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-protocol --features json dropped_file`: exit 0、4 passed / 0 failed。
- `/home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --lib dropped_file`: exit 0、13 passed / 0 failed。Stop、StreamInput、実storage、HTTP、未収束時の結果と排他を含む。全server試験の実行ではない。
- `/home/asaomaro/.cargo/bin/cargo fmt -- --check`: exit 0。`git diff --check` も成功。
- 生ログ: `.git/aidev-notification-fixtures/t1-protocol.log`、`t1-server-fixed.log`、`t1-fmt.log`。T2から使うAPIの未使用警告はこの段階に残る。
- Rootは固定TSの転送順・成功prefix・一括引用と、既存Rustのstorage／Operation／所有境界を直読。T1の独立点検は第1回must 1件、第2回0件。Remote actorの実admitはT2の実bridge試験まで未検証。

### 回帰の負対照

既存HTTPの切断後の応答優先退行は旧候補で9 passed / 1 failed、修正後は現行の認可失効優先へ復帰。生ログは `t1-server.log`。

未収束の修正だけを反転してreleaseを再buildし、実保存のAfterPublish gateと短いworker/cleanup期限で次の失敗を確認した。gate解放とslot回収後に失敗させている。反転時と原本、復元後と固定候補のcmpはいずれもexit 0。生ログ `t1-unsettled-negative.log`:

```text
running 1 test
test runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot ... FAILED

failures:

---- runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot stdout ----

thread 'runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot' (888158) panicked at crates/server/src/runtime/http/dropped_file/tests.rs:427:10:
result must not wait indefinitely for settlement: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1379 filtered out; finished in 2.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後は同じ回帰が成功。期限内Unknown応答、worker保留中の次の受付429、worker解放後の次の受付201を実HTTPとstorageで確認した。保存枠の監督は呼出結果の寿命から独立する。

## T2: SSHの型付き転送と中継

- `/home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --lib dropped_file`: exit 0、22 passed / 0 failed。T1の関連試験を含む最終候補の件数であり、T1の13件と足し上げない。実bridge actorの空ファイル・複数chunk保存、4件の順次ACK、begin ACK前の取消、別IDと不正offset、worker保留中のping・取消、物理path応答時の失効、Completion通知の喪失を含む。
- `cargo test --release --locked -p sodashitsu-machines --lib`: exit 0、0件。これをHello/parserの検証とは数えず、`--test wire` を追加し exit 0、10 passed / 0 failed。
- `cargo fmt -- --check` と `git diff --check`: exit 0。
- 生ログ: `.git/aidev-notification-fixtures/file-t2-r2-server.log`、`file-t2-machines.log`、`file-t2-machines-wire.log`、`file-t2-fmt.log`。正式な独立点検は第1回must 1件、第2回0件。rootは共有Completion、A/Bの入力境界、対応機能の広告、実送信の認可と中断の所有を原文で確認した。
- T1時点で未検証だったRemote actor経由のadmitを、実bridge fixtureで確認した。配布Vue・実OpenSSHを含む経路の受入はT4まで未検証。
- 中間の型確認2エラーは修正済み。編集中の全ターゲット試験は不要なLTOが含まれたため中断。中間候補21件の成功は、最終固定候補の22件と別の実行として保持し、合格総数へ重複計上しない。

### Completion喪失の負対照

永久pendingへの旧変換だけを戻してreleaseを再buildした。実Completion watchのsender喪失を使うScreen試験は次のとおり失敗し、固定版を復元してcmp一致後の同じ試験は成功した。生ログ `file-t2-negative.log`:

```text
running 1 test
test runtime::ws::dropped_file::tests::dropped_file_completion_sender_loss_wakes_screen_with_error ... FAILED

failures:

---- runtime::ws::dropped_file::tests::dropped_file_completion_sender_loss_wakes_screen_with_error stdout ----

thread 'runtime::ws::dropped_file::tests::dropped_file_completion_sender_loss_wakes_screen_with_error' (946758) panicked at crates/server/src/runtime/ws/dropped_file.rs:452:14:
sender loss must wake the screen: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::ws::dropped_file::tests::dropped_file_completion_sender_loss_wakes_screen_with_error

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1388 filtered out; finished in 0.10s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T3: Vueの束・picker・取消・入力

- `pnpm --dir web build`: exit 0。型検査と生成物のbuildを含む。
- 追加ドロップの最終一行ガード前の固定候補で `pnpm --dir web test`: exit 0、50 files / 695 passed。最終ガード後は関連2 files / 167 passedと実Chromiumの追加ドロップ回帰1 passedを確認し、同じunitを合計へ二重計上しない。
- 生ログ: `file-t3-r2-build.log`、`file-t3-r2-unit.log`、`file-t3-busy-final-build.log`、`file-t3-busy-final-unit.log`、`file-t3-busy-final-browser.log`（いずれも `.git/aidev-notification-fixtures/`）。
- 当初の型確認exit 2、旧期待値によるunit 2 failed / 160 passedは修正済み。中間693件と関連165件は最終695件と重複計上しない。
- 追加ドロップの回帰は既存release serverの隔離local HTTPと、`SODA_TEST_ASSET_OVERRIDE=1` による固定Web生成物のテスト用差替えで実施した。配布物全体の実証とは区別し、T4で現在のRust binaryと内包Web資産を再buildして無差替えで受け入れる。
- 独立点検は第1回0、第2回must 1件。追加ドロップ前に元の操作を保持する最小修正を実ブラウザーで確認し、独立再確認はcross／新規最終レビューへ残す。
- RootはClientの物理対象捕捉・専用ID・既知パス列と送信成立、TerminalPaneの操作id・owned focus、PaneView／固定AgentWindowの結線、非対応理由表示を原文で確認した。実OS pickerとSSHでの一連操作はT4まで未検証。

### T3の負対照

接続所有の判定と遅延focus復帰のガードは、各修正を反転した関連unitが各1件失敗し、復元後の固定sourceとのcmp一致を確認した。生ログ `file-t3-r2-negative.log` と `file-t3-r2-focus-negative.log`。

追加dropのガードのみを外しWeb資産を再buildした実ブラウザーの負対照は、元の取消ボタンが消えることにより次のとおり失敗した。復元後のsource、app.js、app.cssは負対照前とcmp一致。生ログ `file-t3-busy-negative.log`:

```text
  1) tests/terminal-dropped-file.spec.ts:120:1 › a second drop preserves the first upload cancellation and ignores its late result

    Error: expect(locator).toBeVisible() failed

    Locator: locator('.pane-surface[data-active=true]').getByRole('button', { name: '送信を取り消す' })
    Expected: visible
    Timeout: 8000ms
    Error: element(s) not found

    Call log:
      - Expect "toBeVisible" locator('.pane-surface[data-active=true]').getByRole('button', { name: '送信を取り消す' }) with timeout 8000ms
      - waiting for locator('.pane-surface[data-active=true]').getByRole('button', { name: '送信を取り消す' })


      136 |     await drag(host);
      137 |     await expect(page.getByRole('alert')).toContainText('別のファイルを送信中');
    > 138 |     await expect(cancel).toBeVisible();expect(requests).toBe(1);
          |                          ^
      139 |     await cancel.click();await expect(cancel).not.toBeVisible();
      140 |     await expect(input(page)).toBeFocused();
      141 |     release();
        at /workspaces/sodashiitsu-rust/web/tests/terminal-dropped-file.spec.ts:138:26

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/terminal-dropped-file-a-se-483ab-and-ignores-its-late-result/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/terminal-dropped-file-a-se-483ab-and-ignores-its-late-result/error-context.md


  1 failed
    tests/terminal-dropped-file.spec.ts:120:1 › a second drop preserves the first upload cancellation and ignores its late result
```


## T4: 配布物と実PTYの結合検証（実施中）

- 現在の固定配布候補: `target/release/soda` SHA-256 `bc70fa81f48a418d60b0d017fec4f40501cb5f96d432f4014ca8929b9dc37afe`、内包 `app.js` SHA-256 `b0a00a6afe898f44a74166895a4162827f41c7e9c2d76e7a0dd526e1824188a0`。Web build・release server buildはexit 0。Web全体は50 files / 696 passed。T3の695件を重複計上しない。生ログ `file-t4-final-web-build.log`、`file-t4-final-web-unit.log`、`file-t4-final-server-build.log`。
- 同候補でlocal/SSHのflowは13 passed / 2 large opt-in skipped / 1 fixture failure。切替後のlocal描画待ちが不足したfixtureを修正し、該当1件は再実行でpassed。追加した同じpaneの実run再起動も1 passed。生ログ `file-t4-final-flow.log`、`file-t4-switch-fixed.log`、`file-t4-final-run-change.log`。全件を再実行して全成功したという記録にはしない。skipした大容量2件は合格に含めない。
- SSHは実 `/usr/bin/ssh` → 隔離Paramiko受け口 → 実B bridge/server/PTY。known prefix、未確定commitの約5秒RPC期限、late応答無視・再送なし、machine切替後の旧path/key破棄をブラウザー送受信とPTYで確認。ParamikoをOpenSSH sshdと呼ばない。
- 通常のtext/image/key paste回帰は同候補で10 passed。生ログ `file-t4-final-clipboard.log`。
- 実OS chooserは `SODA_NATIVE_PICKER=1 pnpm --dir web exec playwright test native-file-picker.spec.ts` で1 passed（8.7秒）。Linux X11/GTK Chromium子プロセスだけの環境で、Playwrightのfocus模擬・chooser interceptを無効化し、実キーでEscape取消、確定・同一ファイル再選択・空ファイル、chooser中の物理server終了と遅延確定を確認。echo・focus reporting・kitty有効で通常blur/focusの報告を保持する。内包asset一致を検査し差替えなし。生ログ `native-picker-final.log`。
- 大容量SSHのmetadata-only観測は20,937msで取消、259 chunk送信、無貼付と待機期限通知。256MiB完了はまだ未達であり合格としない。`file-t4-final-ssh-large-diagnostic.log`。旧Node中継で全chunkを記録した計測は負荷が偏るため正式性能値にしない。速い条件・制限条件とプロセス群別メモリーの評価は継続中。


### 実OS focus報告の負対照

最初に見つけた旧binaryでの失敗はツール出力だけで、生ログファイルが保存されていなかった。そのため現在source/dist/binaryを変更せず、T3コミット `b702e032` の生成済み旧 `app.js`（SHA-256 `d5d10924a53aba5bf35c87d24eb90fc09997920be7d1718dea8db8299fa40e1b`）を負対照専用コピーのrouteで配信し直した。通常native specは無差替えのまま。

`SODA_NATIVE_PICKER=1 SODA_NATIVE_PICKER_NEGATIVE=1 pnpm --dir web exec playwright test --config ../.git/aidev-notification-fixtures/native-picker-negative.config.mjs` はexit 1 / 1 failed。echo・1004・kitty有効の実OS chooser確定後、先頭1回・末尾2回の余分なESC[Iを検出した。生ログ `native-picker-negative.log`:

```text

Running 1 test using 1 worker

(node:1065061) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/native-picker-negative.spec.ts:12:1 › native chooser cancellation, repeated and empty selection use the real terminal
  1) tests/native-picker-negative.spec.ts:12:1 › native chooser cancellation, repeated and empty selection use the real terminal

    Error: terminal input bytes: 1b5b49272f746d702f736f64612d62726f777365722d6532652d3579733963532f73746174652f64726f707065642d66696c65732f736f64612d64726f702d65383766366139612d313839362d343164632d626531662d6339356631633366363064302f5069636b657246696c652e74787427201b5b491b5b49

    expect(received).toMatch(expected)

    Expected pattern: /^'[^']+' $/
    Received string:  "'/tmp/soda-browser-e2e-5ys9cS/state/dropped-files/soda-drop-e87f6a9a-1896-41dc-be1f-c95f1c3f60d0/PickerFile.txt' "

      72 |       await expect(activePane(page)).toContainText('貼り付けました');
      73 |       const emitted = wire.bytes().subarray(operationStart).toString();
    > 74 |       expect(emitted, `terminal input bytes: ${Buffer.from(emitted).toString('hex')}`).toMatch(/^'[^']+' $/);
         |                                                                                        ^
      75 |       const savedPath = emitted.slice(1, -2);
      76 |       expect(await readFile(savedPath)).toEqual(await readFile(path));
      77 |       expect(emitted).toBe(quote(savedPath));
        at /workspaces/sodashiitsu-rust/web/tests/native-picker-negative.spec.ts:74:88

    Error Context: test-results/native-picker-negative-nat-69805-ction-use-the-real-terminal/error-context.md


  1 failed
    tests/native-picker-negative.spec.ts:12:1 › native chooser cancellation, repeated and empty selection use the real terminal
```

通常source2ファイル、dist app.js、binary、通常native specのSHA-256は前後一致。旧assetを使う負対照を配布物の合格検証に含めない。負対照コピーとconfigは `.git/aidev-notification-fixtures/native-picker-negative.spec.ts` と同 `native-picker-negative.config.mjs` に保持する。


### SSHの期限表示で発見した失敗（修正中）

同候補・実native WS、試験Paramiko受け口だけ `SODA_TEST_TCP_NODELAY=1` の単回256MiBでは20,947ms、812 chunk/ACK、ACK中央値73ms/p95 120ms、無貼付。default単回は20,933ms、276 chunk/ACK、中央値284ms/p95 342ms。両者は他作業と並行しており負荷未統制、TCP条件が速度に影響する示唆としてのみ扱う。256MiB完了を示す値ではない。前者は保存失敗表示になり試験失敗、生ログ `file-t4-ssh-nodelay.log`:

```text
[1/1] tests/machine-file-transfer.spec.ts:356:1 › SSH 256 MiB disk file observes completion or the 20 second boundary
tests/machine-file-transfer.spec.ts:356:1 › SSH 256 MiB disk file observes completion or the 20 second boundary
SSH 256 MiB no path; cancel observed 20947 ms after picker, 812 chunks, 812 ACKs, ACK median 73 ms, p95 120 ms; notice: ファイルをサーバーへ保存できませんでした。
×

  1) tests/machine-file-transfer.spec.ts:356:1 › SSH 256 MiB disk file observes completion or the 20 second boundary

    Error: expect(received).toMatch(expected)

    Expected pattern: /待ち時間|確認できません/
    Received string:  "ファイルをサーバーへ保存できませんでした。
    ×"

      455 |       latencies.sort((a,b) => a-b);
      456 |       console.log(`SSH 256 MiB no path; cancel observed ${observedMs} ms after picker, ${chunks} chunks, ${latencies.length} ACKs, ACK median ${latencies[Math.floor(latencies.length/2)]} ms, p95 ${latencies[Math.floor(latencies.length*.95)]} ms; notice: ${notice}`);
    > 457 |       expect(notice).toMatch(/待ち時間|確認できません/);
          |                      ^
      458 |     }
      459 |   } catch (error) {
      460 |     failed = true;
        at /workspaces/sodashiitsu-rust/web/tests/machine-file-transfer.spec.ts:457:22

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/machine-file-transfer-SSH--08fc6-n-or-the-20-second-boundary/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/machine-file-transfer-SSH--08fc6-n-or-the-20-second-boundary/error-context.md


  1 failed
    tests/machine-file-transfer.spec.ts:356:1 › SSH 256 MiB disk file observes completion or the 20 second boundary
```

D19に従い閉じた入力の失敗理由を修正中。base64 helper再利用のisolated microbenchmarkは出力一致、scalar平均5.79ms/chunk、blocks平均8.65ms/chunkで、速度改善根拠がなく変更しない。`native-encoding-bench.log` に原値を保持する。


### 転送性能と参考メモリー（修正前の固定候補）

| 経路・試験条件 | 容量 | 確定から実PTY貼付 | 確認 |
|---|---:|---:|---|
| local、実disk file | 256MiB | 2,742ms | 全SHA-256を転送時間の外で比較 |
| SSH、Paramiko既定TCP | 16MiB | 4,900ms | 実B保存とPTY貼付、全SHA-256一致 |
| SSH、試験受け口だけNODELAY | 64MiB | 4,884ms | 256 chunk/ACK、中央値45ms/p95 58ms、全SHA-256一致 |

単回値であり、未統制の並行作業を含む。生ログ `file-t4-large-measured.log`、`file-t4-ssh-16-default.log`、`file-t4-ssh-64-nodelay.log`。小容量実完了・容量境界と20秒停止を別々に確かめたもので、SSH256MiBの完了性能を推定して受け入れない。

明示ACK遅延の隔離fixtureで、2026-11-28 05:01:45.667/05:01:50.679 UTCの2点、fixture process treeだけ `/proc/*/smaps_rollup` を採取した。Linuxの表示単位kB（1024bytes）、同時刻厳密保証・ピーク値ではない。A server PSS20,346/RSS34,468、B server PSS14,846→14,654/RSS28,924→28,732、bridge PSS3,032/RSS9,040、実ssh PSS3,947/RSS8,648。raw `file-t4-ssh-throttle-memory.log` に親PID・役割・cmdとbrowser各processも保存。browser rendererはPSS218,857→249,809/RSS268,600→299,552で、Playwrightのproxy観測負荷も含むため製品常駐量やバッファ上限の証明としない。

本workの有限バッファ判定は4 decoded chunk窓と2×64KiB独立Part、上限付きJSON、共有単一保存permitのコード・境界試験を根拠とする。正式なidle/load別のOS・CPU・memory比較は親の性能受入へ残す。


### T4で追加した失効と制限の確認

- 明示ACK遅延600ms、試験受け口NODELAYの64MiBは20,334msで取消、122 chunk、パス0、同runの保留キーを解放して後続入力が継続。`file-t4-ssh-throttle-final.log`、1 passed。個別5秒RPC期限を先に踏む1500msの初期fixtureは期待不一致だったため、保持期限を検証できる条件へ調整した。NODELAYでの同1500ms再試行は中断（exit130）、合格に含めない。
- 非対応capabilityは公開machine open応答から当該capだけを除く試験proxyで実ブラウザー確認。対応外理由、選択入口なし、drop既定抑止、file RPC/local POSTなし、URL維持、`file-t4-unsupported.log`、1 passed。
- begin ACK前の取消は `web/tests/client.test.ts` の `cancels before remote begin ACK...` と実B bridge `begin_can_be_cancelled_without_waiting_for_ack` を根拠とする。物理接続失効はpicker ownerのsocket drop unit・既存input disconnect unitに加え、実OS chooser中の実server終了でlate選択を拒否する実証がある。SSH転送途中そのものの物理切断はブラウザーE2E未実施、所有判定とbridge切断の既存試験で補い、実施済みと偽記しない。
- 指定外debug lib buildを中断（exit130）、releaseへ切替。`target/debug` 全体221GiBは既存分を含み、今回の増分は不明。削除していない。


### T4期限修正の検証

- Webの期限後reject修正を含むbuildはexit 0、全体50 files / 698 passed。生ログ `file-t4-expiry-web-build.log`、`file-t4-expiry-web-unit.log`。現在dist app.js SHA-256 `c9fe6427b23820b5f2e09de075e517f9c9fe3e1d38d901f1d38772ca5b32abc8`、app.css `58384bf4a9672a8f26ee816e39fdcded53eae7b5f3f603e93be0093e56bbffbc`。旧698未満のunitを重複計上しない。
- 修正済みRustの実worker閉鎖回帰は1 test / 4 cases passed。期限切れ/有効ownerをPart/Completeの各送信で確かめた。生ログ `stream-owner-positive.log`。同じコンパイル済みテストbinaryを負対照build完了前に保存し、rootが `dropped_file` filterで関連23 tests / 0 failedを確認した。`stream-owner-positive-all.log`、保存binary SHA-256 `ab724c10903e57913c0d945c347826e2357562313d37289a8d693698a02b3826`。新回帰が同binaryでも成功することを含めて固定候補を識別し、既存22件への影響を再コンパイル無しで確認した。全server1390件を実行したと扱わない。
- Clientのcatch追加一行だけを反転した負対照はprefixなし・ありの2 failed。復元後cmp一致、同2件passed、client全162件もpassed（全698に包含）。生ログ `client-deadline-negative.log`、`client-deadline-positive.log`、`client-deadline-full.log`。実出力:

```text

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/client.test.ts (162 tests | 2 failed | 160 skipped) 65ms
   × expires a rejected upload after its deadline before the timer callback (saved prefix false) 55ms
   × expires a rejected upload after its deadline before the timer callback (saved prefix true) 7ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 2 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/client.test.ts > expires a rejected upload after its deadline before the timer callback (saved prefix false)
AssertionError: expected [ 'outcome_unknown' ] to include 'dropped_file_timeout'
 ❯ tests/client.test.ts:2213:23
    2211|     reject(new Error('upload failed'));
    2212|     await tick(); await tick();
    2213|     expect(f.notices).toContain('dropped_file_timeout');
       |                       ^
    2214|     expect(progress).toContain('timeout');
    2215|     expect(progress).not.toContain('partial');

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/2]⎯

 FAIL  tests/client.test.ts > expires a rejected upload after its deadline before the timer callback (saved prefix true)
AssertionError: expected [ 'sending', 'partial', 'timeout' ] to not include 'partial'
 ❯ tests/client.test.ts:2215:26
    2213|     expect(f.notices).toContain('dropped_file_timeout');
    2214|     expect(progress).toContain('timeout');
    2215|     expect(progress).not.toContain('partial');
       |                          ^
    2216|     expect(progress).not.toContain('failed');
    2217|     expect(fileBytes(socket)).toEqual(['k']);

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[2/2]⎯


 Test Files  1 failed (1)
      Tests  2 failed | 160 skipped (162)
   Start at  14:03:47
   Duration  1.09s (transform 82%, import 11%, tests 7%)

```


RustはPart/Completeのsend失敗分類2箇所だけをStorage固定へ戻してreleaseで再build。実workerの期限終了後Part回帰が0 passed / 1 failed（exit101）、TimeoutとStorageの違いで失敗した。生ログ `stream-owner-negative.log`:

```text
running 1 test

thread 'runtime::bridge::service_tests::dropped_file::closed_remote_worker_reports_deadline_or_storage_for_part_and_finish' (1238679) panicked at crates/server/src/runtime/bridge/service_tests/dropped_file.rs:310:13:
assertion `left == right` failed: expired=true finish=false
  left: Err(Storage)
 right: Err(Timeout)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::bridge::service_tests::dropped_file::closed_remote_worker_reports_deadline_or_storage_for_part_and_finish ... FAILED

failures:

failures:
    runtime::bridge::service_tests::dropped_file::closed_remote_worker_reports_deadline_or_storage_for_part_and_finish

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1389 filtered out; finished in 0.12s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

負対照後のingress原本cmp、5ファイルのSHA-256照合はすべて一致。rootも独立にT4第2回点検へ渡したsnapshot全文と5ファイルをbyte比較して一致を確認した。`stream-owner-fixed-sha256.log` に記録。最初のpositiveテストbinaryも保存されているため、負対照で置き換わったtarget側test binaryを修正版と誤って再利用しない。配布binは復元済み修正版sourceから別途buildする。


### 最終配布候補

期限分類とClient catchを含むrelease server buildはexit 0。`soda` SHA-256 `4fe8480c6a547886ea6509deb0312df62fe8d2539933781f59307db0f0901cb4`、dist app.js `c9fe6427b23820b5f2e09de075e517f9c9fe3e1d38d901f1d38772ca5b32abc8`。生ログ `file-t4-expiry-server-build.log`。ここからSSH切断と期限表示を無差替えで最終検証する。既存positive unitの固定sourceと同一であり、負対照のStorage固定sourceではないことをrootがbyte比較で確認した。


最終配布候補の実SSH browser WS物理切断→再接続は1 passed。実Bに保存済み2件は残り、遅いcommit応答と保留キーは新接続へ流れず、新規LIVEだけが同runへ入力された。local HTTP fallbackなし。生ログ `file-t4-final-socket.log`。先述の未実施だった転送中SSH切断の穴はこの実証で閉じた。

同候補・試験受け口NODELAYで256MiBは15,895msで実PTY貼付まで完了、1024 chunk/ACK、ACK中央値46ms/p95 65ms、全SHA-256一致。生ログ `file-t4-expiry-ssh256.log`。この実行では20秒通知の再現はなく、大容量完了の実証として区別する。過去の並行build下の計測とは負荷未統制なので、期限処理の修正が速度を改善したとは結論しない。明示的な遅延条件で最終候補の期限処理を別途確認する。


最終候補の明示遅延再確認は1 passed。64MiB/ACK600ms遅延/NODELAY、20,215msで期限通知・パス0・同run保留キー解放、126 chunks。20,048msの実RPC `run_changed` を受けても期限表示を保つ。生ログ `file-t4-expiry-throttle.log`。T4の実装・結合検証を完了し、crossへ進む。


## 受け入れ基準ごとの判定

| 基準 | 判定 | 根拠 |
|---|---|---|
| AC1 | pass | 配布Chromiumのlocal/SSH複数・空/日本語/引用符/同名、Bの実保存バイト、folder/不正drop/URL不移動 |
| AC2 | pass | 引用列・一回pane_input・末尾空白・前後keys・Enterなし・実bracketed mode、known/unknown後続失敗とcommit late無再送 |
| AC3 | pass | scope/run/物理応答unitと実SSH machine切替・物理socket close再接続、local同pane再起動、実OS chooser中のserver終了 |
| AC4 | pass | 束境界、4chunk/2Part/単一permit、pause中ping/cancel、実256MiB local/SSH完了、明示600ms遅延で20秒無貼付/keys解放、実settlement回収 |
| AC5 | pass | embedded asset byte一致・実Chromium/OpenSSH/Paramiko/B/PTY、上記失効とnormal clipboard10件、境界unit、保管/限界の案内 |
| AC-I1 | pass | picker/drop/進行/完了/failedと対応外理由、pane外・不正dropで送信/通常ナビゲーションなし |
| AC-I2 | pass | OS chooser Escape取消とlate確定拒否、追加dropでも元cancel保持、明示取消と20秒の既知prefix全破棄、途中failureとの差 |
| AC-I3 | pass | CtrlShiftM→Tab→Enter/Spaceと実OSキーで取消/確定/同一再選択、通常PTY入力まで |
| AC-I4 | pass | owner/revision unit、追加drop browser、実OS確定復帰・別操作を遅い結果で奪わない、正規FocusOut/Inを各一回維持 |
| AC-I5 | pass | 同一有界input列、native chooserで余分ESC[Iなし（負対照は失敗）、期限後keys解放と普通入力/画像text paste回帰 |

正式testの合格件数は重複を除く766ケース（Web698、server関連23、protocol4、machine wire10、file-transfer E2E20、native chooser1、clipboard E2E10）。複数候補で積み上げた結果であり、同一コマンドで766件を一度に実行したという意味ではない。反転による意図的失敗、中間fixture失敗、skip、同じケースの繰返し・size条件比較・smoke再確認はこの合計へ追加しない。配布物が異なる実行と最終候補での再確認は上記の各記録で区別する。

## 未検証の穴（対象外・環境制約）

- Windows/macOS、別OS/OSアカウント/実外部SSH機、TUI OS drop、file link/open/download/元パス解決はこのworkの受入対象外。SSH peerはテスト用Paramikoであり実OpenSSH sshdではない。
- native chooserはLinux X11/GTK条件。Wayland portalを含む全desktop組合せの確認は未実施。
- 正式なidle/load・OS別CPU/PSS/RSS/peak比較は親の性能受入へ継承。ここにある単回転送時間/2点memoryは参考条件付き実測であり、常駐資源の比較試験を代替しない。
- 最大256MiBの20秒完了は回線/負荷に依存し保証しない。期限時の無貼付・入力解放は容量上限と独立して確認した。


## 起動確認（コミット済み候補・作業フォルダ外）

product固定commit `6eacae9a`、detached worktree `/workspaces/sodashiitsu-rust-file-transfer-smoke-6eacae9a`。rootのproduct差分が空・同commitのassetが一致し、同product sourceから作ったSHA `4fe8480c6a547886ea6509deb0312df62fe8d2539933781f59307db0f0901cb4` の保存binaryを使用。別targetを全量buildせず、既存node_modulesをsymlinkして隔離state/portでlocal複数・実SSH複数の最初の使える状態まで検証した。

aidev configをこの固定起動確認用の対象コマンドに一時限定し `aidev smoke` を実施、finallyで元bytesへ戻し一致確認。通常configには `scripts/smoke --web-file-transfer` の再実行入口を登録済み。全unitを再実行していない。pnpmの自動依存確認はsymlinkを実directoryと認めずwarningを出したが、保存済み依存を使ったChromiumの実2件は実行され合格、smoke exit0。依存の新規install成功とは扱わない。生ログ `file-transfer-fixed-6eacae9a-smoke.log`:

```text
smoke: 20261128-native-web-file-transfer
$ cd /workspaces/sodashiitsu-rust-file-transfer-smoke-6eacae9a && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/file-transfer-6eacae9a/soda pnpm --dir web exec playwright test terminal-dropped-file.spec.ts machine-file-transfer.spec.ts --grep 'files reach the selected SSH run|multiple local files preserve'
✓ Lockfile passes supply-chain policies (verified 11d ago)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashiitsu-rust-file-
      transfer-smoke-6eacae9a/web/node_modules": workspace hoist directory is
      not a real directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 2 tests using 1 worker

(node:1251697) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/machine-file-transfer.spec.ts:24:1 › files reach the selected SSH run in order with exact bytes
[2/2] tests/terminal-dropped-file.spec.ts:120:1 › multiple local files preserve order, bytes and one non-executing paste
  2 passed (23.1s)
smoke: pass (exit 0)
```

config復元後のbytesは起動前と一致。固定worktreeは検証用に保持し削除していない。
