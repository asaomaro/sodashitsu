# テスト結果 · Sixel画像CLI

## 実行したもの

実装工程内の検証は下記の範囲で成功した。固定コミットの外部起動確認も終了0。生ログのcode fence内には出力どおりの行末空白を保持している。

## 失敗の証跡

### 実装工程内の実CLI結合検証 R1

`SODA_TEST_FIXED_BIN_DIR`で保存済み候補を指定した通常入口。実行env・tool JSON・stdout/stderr・exitは`.git/aidev-notification-fixtures/sixel-verification/t3-positive-v1/`に保存。Playwright 2 passed / 2 failed、入口exit 1。GTKへは到達していない。

```text
$ ./scripts/smoke --sixel-cli-images

Running 4 tests using 1 worker

(node:2961933) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/4] tests/machine-terminal-sixel-images.spec.ts:9:1 › real SSH Chafa images belong to the selected machine and run
  1) tests/machine-terminal-sixel-images.spec.ts:9:1 › real SSH Chafa images belong to the selected machine and run 

    Error: expect(received).not.toBe(expected) // Object.is equality

    Expected: not "8b161528b5fa"

      75 |   await expect.poll(async()=>(await records(logdir,'B')).filter(v=>v.event==='ready').length).toBeGreaterThan(1);
      76 |   const restartedNonce=(await records(logdir,'B')).filter(v=>v.event==='ready').at(-1).nonce;
    > 77 |   expect(restartedNonce).not.toBe(remoteDraw.nonce);await expect(output(page)).toContainText(`READY_B_${restartedNonce}`);await expect(tile).toHaveCount(0);await draw('B');
         |                              ^
      78 |   await expect.poll(()=>commits().at(-1)?.run_id).not.toBe(run);
      79 |   const beforeRestart=commits().at(-1).run_id;child.stdin.write('restart-image-peer\n');
      80 |   await expect.poll(()=>queue.some(v=>v.event==='image-peer-restarted'),{timeout:25000}).toBe(true);
        at /workspaces/sodashiitsu-rust/web/tests/machine-terminal-sixel-images.spec.ts:77:30

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/machine-terminal-sixel-ima-a621f-he-selected-machine-and-run/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/machine-terminal-sixel-ima-a621f-he-selected-machine-and-run/error-context.md


(node:2963084) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[2/4] tests/terminal-sixel-images.spec.ts:11:1 › real Chafa pixels and text remain owned by the current local run
[3/4] tests/terminal-sixel-images.spec.ts:51:1 › unfinished transfer leaves the same run responsive and cancellation allows real Chafa
  2) tests/terminal-sixel-images.spec.ts:51:1 › unfinished transfer leaves the same run responsive and cancellation allows real Chafa 

    Error: expect(locator).toBeVisible() failed

    Locator: locator('.pane-surface[data-active=true]').locator('.xterm-selection div').first()
    Expected: visible
    Timeout: 8000ms
    Error: element(s) not found

    Call log:
      - Expect "toBeVisible" locator('.pane-surface[data-active=true]').locator('.xterm-selection div').first() with timeout 8000ms
      - waiting for locator('.pane-surface[data-active=true]').locator('.xterm-selection div').first()


      63 |   const focus=page.getByRole('button',{name:'＋ タブ追加',exact:true});await focus.focus();await expect(focus).toBeFocused();
      64 |   const beforeGate=wire.received.length;await writeFile(join(logdir,`A-${nonce}.gate`),'go');const gateMarker=`RELEASED_A_${nonce}_1`;
    > 65 |   await expect(output(page)).toContainText(gateMarker);await waitCommit(wire.received,wire.sent,beforeGate,pane,run,gateMarker,true);await expect(focus).toBeFocused();await expect(selection.first()).toBeVisible();
         |                                                                                                                                                                                                        ^
      66 |   await input(page).click();await expect(selection).toHaveCount(0);
      67 |   await imageRows(activePane(page).locator('.terminal-image-tile'),logdir,'A',nonce,1,true);await painted(page,activePane(page).locator('.terminal-image-tile').first(),logdir,'A',nonce,1,true);
      68 |   await input(page).click();const eraseStart=wire.received.length;await input(page).press('e');const erased=await operationMarker(logdir,'A',nonce,'e',0,'ERASED');await expect(output(page)).toContainText(erased);await waitCommit(wire.received,wire.sent,eraseStart,pane,run,erased,false);await input(page).press('u');const cancelStart=wire.received.length;await input(page).press('v');const cancelled=await operationMarker(logdir,'A',nonce,'v',0,'CANCELLED');await expect(output(page)).toContainText(cancelled);await waitCommit(wire.received,wire.sent,cancelStart,pane,run,cancelled,false);
        at /workspaces/sodashiitsu-rust/web/tests/terminal-sixel-images.spec.ts:65:200

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/terminal-sixel-images-unfi-90634-cellation-allows-real-Chafa/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/terminal-sixel-images-unfi-90634-cellation-allows-real-Chafa/error-context.md


(node:2964204) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[4/4] tests/terminal-sixel-images.spec.ts:77:1 › Sixel asset budget rejects excess while terminal input continues
  2 failed
    tests/machine-terminal-sixel-images.spec.ts:9:1 › real SSH Chafa images belong to the selected machine and run 
    tests/terminal-sixel-images.spec.ts:51:1 › unfinished transfer leaves the same run responsive and cancellation allows real Chafa 
  2 passed (1.1m)

```

SSHのnonce選択はディレクトリの並びを時系列と仮定していた。選択範囲の失敗は画像到着前のキー操作も含め切分け中。修正前の証跡を保持する。

## 受け入れ基準ごとの判定

AC1–5: pass。下記の実観測と固定コミット5b3db263の外部起動で確認。

## 起動確認（smoke）

固定コミット5b3db263の別worktreeで正式aidev smokeが成功。下記に生出力を保持。

## 未検証の穴

今回の範囲の未検証skipは0。最終独立レビューR1も指摘0で完了。GTK、負対照、修正後結合試験、外部起動はいずれも成功した。

## 実装工程内の検証結果（候補固定）



- **AC1**: ローカル Chromium は `t3-positive-v1/smoke.log`、実 OpenSSH 選択先 Chromium は `t3-positive-v2/browser.log`、Linux X11 上の Wry/WebKitGTK は `t3-positive-v2/gtk.exit`（0）と `gtk/observation.json`・`draw.png`・`a-draw.png`。実 Chafa の出力と画素・文字を確認し、PTY の CSI 16 t 応答からセル実寸を得て実行。主担当が GTK の両画像を実見した。`gtk/observation.json` は青の中心 `[15,158,240,255]` と 960 pixels、固定 target・ACK と入力の記録を含む。ローカルWebと専用窓では未完了DCSの間に画像がなく、完了後に画像が現れることも観測した。
- **AC2**: Chromium の表示・文字、画像の選択とフォーカス、履歴・再購読、上書き・消去、同一 run への入力と応答をケースで確認。専用窓では `gtk/selection-after-image.json`、`layout-selection.json`、`history.png`、`observation.json` と画像 commit/ACK を記録。
- **AC3**: 実 OpenSSH の切替・再接続・run 交代を `t3-positive-v2/browser.log` の machine case で検証。固定窓の target および異なる色の A/B は `gtk/observation.json` と採取 JSON・画像で確認。
- **AC4**: vendor、terminal、server の関連ケースが構文・期限・取消・入力／画像枠・poison・EOF と正常処理への復帰を検査。Chromium の未完了転送と asset budget ケースも成功。旧同grid guardを復元した負対照は `web-inline-negative.log`（1件失敗、イベント期待1・実際0）と `.exit`、元ソース復元の `web-negative-restore-cmp.exit`（0）、再正例 `web-inline-restored.log`（1件成功）。VTE取消の負対照も終了101で失敗し、cmp復元0・保存正例1件成功と候補SHA不変を確認した。
- **AC5**: `fmt.log`、`vendor.log`、`terminal.log`、`server-owner.log`、`server-inline.log`、`web-typecheck.log`、`web-unit.log`、`web-build.log`、`web-inline-positive.log`。標準 terminal suite の ignored `live::tests::captured_chafa_split_image` は保存済み positive binary と個別 fixture で実行し `terminal-fixture.log` で1件成功。正式な外部worktree起動確認は成功。全差分の独立最終レビューR1も指摘0で完了。

## 件数と試験の来歴

vendor 4構成は成功した構成別実行305件、テスト名で重複を除くと VTE 59＋kernel 156＝215件。terminal は通常70件に別途の ignored 1件を加えて71件。server は owner 5件・inline 3件。Web unit は53 files / 735 tests 成功だが、通常 reporter に個別名がなく名前単位の重複照合は未実施。実 DOM は5ケース成功、うち1ケースを復元後に再実行して成功。Chromium 実 CLI は R1 の4件中2件成功・2件失敗し、fixture を修正した R2 で失敗した2件が成功した（製品候補は同一、試験 fixture は異なる）。GTK は1シナリオ、exit 0。構成別実行回数と論理テスト数を混ぜず、`verification-counts.md` / `.json` に内訳と確認できた実名を残す。

R1 の失敗は fixture の前提・観測手順に関するもので、同一の製品候補で修正後の2ケースが通った。失敗ログ `t3-positive-v1/smoke.log` は残し、製品の正例実行として書き換えない。`source-freeze.json`・`source-freeze-r2.json` と candidate hashes を参照。

主担当は設計前に DEC VT330/340、XTerm、Chafa の原典・実 CLI の収録、固定 TypeScript の実装を自ら確認した。出所・hash・採取条件は work の `research.md` と `.git/aidev-notification-fixtures/sixel-cli-primary/` に記録。

検証は今回の Linux ローカル Web・選択した Linux SSH 先 Web・Linux X11 の固定 run WebKitGTK に限る。全 Sixel 仕様、他 OS・他デスクトップ環境、独立 TUI 外側端末への画像出力はスコープ外であり、今回の結果から検証済みとしない。

## 負対照の生出力

### VTE取消callbackだけを一時無効化

```text
$ cargo test --manifest-path <scratch>/negative-vendor-workspace/Cargo.toml --release --locked --lib -p vte --no-default-features --features std,ansi -- ansi::tests::sixel_routes_only_complete_dcs_and_preserves_status --exact
warning: resolver for the non root package will be ignored, specify resolver at the workspace root:
package:   /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/sixel-verification/negative-vendor-workspace/alacritty_terminal/Cargo.toml
workspace: /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/sixel-verification/negative-vendor-workspace/Cargo.toml
   Compiling vte v0.15.0 (/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/sixel-verification/negative-vendor-workspace/vte)
    Finished `release` profile [optimized] target(s) in 1.77s
     Running unittests /workspaces/sodashiitsu-rust/third_party/vte/src/lib.rs (target/release/build/vte/ff6cb449a77ca862/out/vte-ff6cb449a77ca862)

running 1 test
test ansi::tests::sixel_routes_only_complete_dcs_and_preserves_status ... FAILED

failures:

---- ansi::tests::sixel_routes_only_complete_dcs_and_preserves_status stdout ----

thread 'ansi::tests::sixel_routes_only_complete_dcs_and_preserves_status' (2977404) panicked at /workspaces/sodashiitsu-rust/third_party/vte/src/ansi.rs:2246:9:
assertion `left == right` failed
  left: (1, 0)
 right: (1, 1)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    ansi::tests::sixel_routes_only_complete_dcs_and_preserves_status

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 55 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p vte --lib`

```

### Vueの旧same-grid guardだけを一時復元

```text
[WebServer] (node:2966662) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
[WebServer] (Use `node --trace-warnings ...` to show where the warning was created)

[WebServer] (node:2966716) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
[WebServer] (Use `node --trace-warnings ...` to show where the warning was created)


Running 1 test using 1 worker

(node:2966801) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/inline-paint.spec.ts:56:1 › initial fit reports measured pixels even when the snapshot grid already matches
  1) tests/inline-paint.spec.ts:56:1 › initial fit reports measured pixels even when the snapshot grid already matches 

    Error: expect(received).toHaveLength(expected)

    Expected length: 1
    Received length: 0
    Received array:  []

      63 |   expect(result.box.width).toBeGreaterThan(10);
      64 |   expect(result.box.height).toBeGreaterThan(10);
    > 65 |   expect(result.events).toHaveLength(1);
         |                         ^
      66 |   expect(result.events[0]!.snapshotGrid).toEqual([2,1]);
      67 |   expect(result.events[0]!.size.slice(0,2)).toEqual([2,1]);
      68 |   expect(result.events[0]!.size.slice(2)).toEqual([Math.round(result.screen.width),Math.round(result.screen.height)]);
        at /workspaces/sodashiitsu-rust/web/tests/inline-paint.spec.ts:65:25

    Error Context: test-results/inline-paint-initial-fit-r-a2f43-apshot-grid-already-matches/error-context.md


  1 failed
    tests/inline-paint.spec.ts:56:1 › initial fit reports measured pixels even when the snapshot grid already matches 

```

いずれも意図した失敗であり、合格件数に含めない。元ソースのcmpは0、VTEは保存した正例binaryで1件、Vueは復元後の同じDOM試験で1件成功。候補binary・配布assetsのSHAも不変。

## 証跡の保存と制約

`evidence/coding-verification.tar.gz`に元ログ、終了コード、通信・画素・CLI記録、ソース凍結manifest、各tool返却JSONとバイナリSHAを保存した。実行ファイルそのものはscratchに保持しarchiveには含めない。最初のfmtのtool返却JSONは保存helperのbtoa利用で失われた（logとexitは保持）。Web3コマンドの記録保存自体に使った補助コマンドの返却JSONも未保存。これらを全raw metadata保存済みとは扱わない。追加owner試験後の主担当fmt checkは終了0。

## 起動確認（test工程）

コミット`5b3db263`を`/workspaces/sodashiitsu-rust-sixel-cli-smoke-5b3db263`へdetached checkoutし、同一バイトのVue配布物と保存済み製品候補を使用。rootでaidev smokeを起動し、そのコマンドが外部worktreeの通常入口へ移動する。単体や製品buildは繰り返さず、4つのCLI flowとGTK固定runの起動だけを再確認した。

```text
smoke: 20261128-native-sixel-cli-images
$ cd /workspaces/sodashiitsu-rust-sixel-cli-smoke-5b3db263 && env SODA_TEST_FIXED_BIN_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/sixel-verification/candidate-v1 SODA_TEST_CHAFA=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/kitty-cli-primary/extracted/usr/bin/chafa SODA_TEST_CHAFA_LIBS=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/kitty-cli-primary/extracted/usr/lib/x86_64-linux-gnu SODA_TEST_XVFB=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/gui/usr/bin/Xvfb SODA_TEST_SIXEL_LOGDIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/sixel-verification/external-smoke/observations ./scripts/smoke --sixel-cli-images
✓ Lockfile passes supply-chain policies (verified 12d ago)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashiitsu-rust-sixel-cli-
      smoke-5b3db263/web/node_modules": workspace hoist directory is not a
      real directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 4 tests using 1 worker

(node:2984687) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/4] tests/machine-terminal-sixel-images.spec.ts:9:1 › real SSH Chafa images belong to the selected machine and run
[2/4] tests/terminal-sixel-images.spec.ts:11:1 › real Chafa pixels and text remain owned by the current local run
[3/4] tests/terminal-sixel-images.spec.ts:51:1 › unfinished transfer leaves the same run responsive and cancellation allows real Chafa
[4/4] tests/terminal-sixel-images.spec.ts:77:1 › Sixel asset budget rejects excess while terminal input continues
  4 passed (1.3m)
dbus-daemon[2987404]: Cannot setup inotify for '/root/.local/share/dbus-1/services'; error 'Permission denied'
dbus-daemon[2987404]: [session uid=0 pid=2987404] Activating service name='org.a11y.Bus' requested by ':1.0' (uid=0 pid=2987405 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-sixe" label="kernel")
dbus-daemon[2987404]: [session uid=0 pid=2987404] Successfully activated service 'org.a11y.Bus'
dbus-daemon[2987420]: Activating service name='org.a11y.atspi.Registry' requested by ':1.0' (uid=0 pid=2987405 comm="/usr/bin/python3 /workspaces/sodashiitsu-rust-sixe" label="kernel")
dbus-daemon[2987420]: Successfully activated service 'org.a11y.atspi.Registry'
SpiRegistry daemon is running with well-known name - org.a11y.atspi.Registry
dbus-daemon[2987404]: [session uid=0 pid=2987404] Activating service name='org.gtk.vfs.Daemon' requested by ':1.5' (uid=0 pid=2987431 comm="/workspaces/sodashiitsu-rust/.git/aidev-notificati" label="kernel")
dbus-daemon[2987404]: [session uid=0 pid=2987404] Successfully activated service 'org.gtk.vfs.Daemon'
libEGL warning: DRI3 error: Could not get DRI3 device
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
libEGL warning: DRI3 error: Could not get DRI3 device
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
libEGL warning: DRI3 error: Could not get DRI3 device
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
A connection to the bus can't be made
smoke: pass (exit 0)

```

終了0、4 browser casesとGTK1 scenario成功。pnpmは依存の事前検査で共有node_modulesのsymlinkをhoistできない警告を出したが、既存依存で試験を続けて成功した。DBus/DRI3の環境警告も保持。証跡集約の最初のhelperは自分で作成したnode_modules symlinkを未追跡ファイルとして検出し停止したため、そのsymlinkだけを実体照合して取り外し、git status空を確認した。製品試験は再実行していない。設定は元bytesへ復元しSHA-256 `001bab3ea57820ae354cdca38df0a29d2e4ad8338e6f5c03450f834cdca88f0f`も一致した。

論理検証件数はvendor215、terminal71、server8、Web735、DOM5、実CLI4、GTK1の計1039。vendor構成の重複、復元後の再確認と外部起動による再実行はこの値に加算しない。Web735は実ランナー集計であり、ログにない個別名の照合まで済んだとは主張しない。

## 最終判定

AC5/5成功、skip0、独立最終レビューR1 must/should/nit 0。T1 `9163c8ee`、T2 `c7fde16a`、T3と外部検証候補 `5b3db263`を個別にローカルコミットした。配布コードの追加変更はなく、最終文書で対応文法と上限を補足した。親の67項目のうちT13.01の一部を閉じた結果であり、全移行の完了ではない。
