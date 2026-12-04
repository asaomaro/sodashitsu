# テスト結果 — Webグラフからのペイン追加

現在の結果: 全12ACを受入、253単体・契約試験と実TTY2群・配信browser3件が通過。独立最終レビューはmust/should/nitすべて0。以下は修正前の失敗を含む時系列証跡で、最終判定は末尾のAC表に記す。

## coding中の限定確認

base main `d8ca296a`。rootが実UID・私有HOME/tmp/XDGと既存release targetで実行。immutable log/JSONは `.git/aidev-notification-fixtures/local-work-inspection-primary/web-graph-pane-*`。

- `web-graph-pane-t1-protocol-v1`: exit0、11.632秒。`cargo test --release --locked -p sodashitsu-protocol --features json --lib graph_pane::tests` は8件PASS、failed0、ignored0。必須nullable/closed shape、要求の種類と名前の相関、2軸settled、NameConflict、8KiB境界を確認。

protocolの担当を止めて対象ファイルを凍結し、rootのscoped fmt後にprotocol crateだけを実行した。独立したserver所有処理の担当は別ファイルを編集中であり、この実行はserver/TUIをコンパイル・検証したものではない。

- `web-graph-pane-t1-server-v1`: exit0、379.161秒。server/TUI `cargo check --release --locked ... --tests` PASS。serverのledger10件、接続断/idempotency・接続断後の実Qwen命名/明示競合/自動名・起動失敗続行・監督失敗続行・候補差替の各1件、通常CLI `start_ws::` 5件、TUIの凍結確認1件がPASS（server20件+TUI1件、failed/ignored0）。共有protocol8件と合わせ29件。T1所有試験の不足は独立点検で検出し、追加待ち。

- `web-graph-pane-t1-ownership-v1`: exit0、225.434秒。追加した実PTYのDropと期限の限定試験は各1件PASS（failed/ignored0）。製品コードは前runから不変更。累計31件。
- `web-graph-pane-t1-fmt-v1`: `cargo fmt -- --check` exit0、5.638秒。

- `web-graph-pane-t1-terminal-failure-v1`: exit0、225.903秒。期限内でUnobservedを確定した予約への新鮮な実PTY観測を拒否し、Failed維持・Drop後の解放・同名再利用を1件PASS。製品コード不変更、failed/ignored0。累計32件。最後の試験追加は対象ファイルのscoped fmtとdiff checkで確認。

## 失敗の証跡

この限定確認では失敗していない。

## 初期限定確認時の受入状況（履歴）

T1の結線は限定試験を通過。taskcheck R1/R2の所有試験不足は計3件の限定試験追加でrootが確認した。上限2回のため修正差分の独立再確認はD7に従いfresh finalへ引き継ぐ。全12ACはまだ未受入で、通常クライアントと正式結合・独立最終は未実行。T2/T3は未着手。

## T2 修正前の再現 — 続行の明示busy拒否

`web-graph-pane-t2-tui-busy-red-v1`: exit101、42.833秒。rootが実UID/私有環境・release targetで新規の2試験を個別実行し、双方が狙ったassertionで失敗。各1件FAIL、コンパイルエラーなし。製品修正前に記録した。修正前bytes/modeはprivate `t2-busy-before-fix` に保存。

```text
running 1 test
test view::tab::graph::forms::tests::continue_busy_rejection_allows_manual_retry_but_uncertain_errors_do_not ... FAILED

failures:

---- view::tab::graph::forms::tests::continue_busy_rejection_allows_manual_retry_but_uncertain_errors_do_not stdout ----

thread 'view::tab::graph::forms::tests::continue_busy_rejection_allows_manual_retry_but_uncertain_errors_do_not' (4078201) panicked at crates/tui/src/view/tab/graph/forms.rs:1689:13:
assertion `left == right` failed: busy
  left: false
 right: true
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::graph::forms::tests::continue_busy_rejection_allows_manual_retry_but_uncertain_errors_do_not

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 430 filtered out; finished in 0.00s

```

```text
running 1 test
test connection::tab::graph::tests::correlated_continue_busy_releases_reconstructed_latch_only_for_wire_rejection ... FAILED

failures:

---- connection::tab::graph::tests::correlated_continue_busy_releases_reconstructed_latch_only_for_wire_rejection stdout ----

thread 'connection::tab::graph::tests::correlated_continue_busy_releases_reconstructed_latch_only_for_wire_rejection' (4078214) panicked at crates/tui/src/connection/tab/graph.rs:510:13:
assertion `left == right` failed
  left: false
 right: true
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    connection::tab::graph::tests::correlated_continue_busy_releases_reconstructed_latch_only_for_wire_rejection

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 430 filtered out; finished in 0.00s

```


## T2 Web最初のビルド失敗

`web-graph-pane-t2-web-v1`: exit2、2.700秒。型検査の構文エラーで停止し、Vite/Vitestは未実行。修正前の生出力:

```text
RUN --dir web build
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
src/components/GraphPaneDialog.vue(25,217): error TS1005: ')' expected.
[ELIFECYCLE] Command failed with exit code 2.
```

## T2 Web型検査の失敗

`web-graph-pane-t2-web-v2`: exit2、7.863秒。最初の構文修正後、vue-tscの次の型エラーで停止。Vite/Vitest未実行。修正前の生出力:

```text
RUN --dir web build
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
src/components/GraphPaneDialog.vue(77,168): error TS2322: Type 'true' is not assignable to type 'false'.
[ELIFECYCLE] Command failed with exit code 2.
```

## T2 TUI限定確認

`web-graph-pane-t2-tui-green-v1`: exit0、41.465秒。`cargo test --release --locked -p sodashitsu-tui --lib graph::` 30件PASS、failed/ignored0。修正前に失敗したbusyの2試験と別operation拒否の抑止を含む。接続側fixtureは修正で追加したContinueRequest相関を埋めており、解除条件の本来のassertionは維持。既存グラフのフォーム・配置・端末境界も対象内で通過。T1のTUI1件と重なるため累計のunique加算は29件（T1/T2計61件、Web未通過）。

## T2 Web操作保持の修正前再現

`web-graph-pane-t2-web-owner-red-v1`: exit1、0.740秒。対象owner試験7件中3件が狙ったassertionでFAIL、4件PASS。旧結果保持下の新add未送信、初回readback attempt2、既知失敗1から最新成功3への回復が失敗。製品ロジック修正前に記録し、元bytes/modeをprivate t2-owner-before-fixへ保存。生出力:

```text
RUN --dir web exec vitest run tests/graph-pane-operation.test.ts

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/graph-pane-operation.test.ts (7 tests | 3 failed) 10ms
   ❯ graph pane operation ownership (7)
     ✓ retains an attempted unknown and does not retry mutation on readback 1ms
     ✓ latches uncertain continue despite an old failure readback 0ms
     ✓ unlocks only a correlated busy rejection 0ms
     × reports a new add that was not submitted while keeping the previous result 3ms
     × recovers the latest attempt when the first add reply was lost 1ms
     × adopts a later current attempt after another session continued twice 2ms
     ✓ never discards a known pane or regresses a terminal phase 0ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 3 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/graph-pane-operation.test.ts > graph pane operation ownership > reports a new add that was not submitted while keeping the previous result
AssertionError: expected undefined to be 'not_submitted' // Object.is equality

- Expected:
"not_submitted"

+ Received:
undefined

 ❯ tests/graph-pane-operation.test.ts:37:20
     35|     const old=owner.value;
     36|     const status=await owner.add({...request,operation_id:'00000000-00…
     37|     expect(status).toBe('not_submitted');
       |                    ^
     38|     expect(owner.value).toBe(old);
     39|   });

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/3]⎯

 FAIL  tests/graph-pane-operation.test.ts > graph pane operation ownership > recovers the latest attempt when the first add reply was lost
AssertionError: expected null to deeply equal { …(7) }

- Expected:
{
  "attempt": 2,
  "boot_id": "00000000-0000-4000-8000-000000000001",
  "location": {
    "pane_id": "00000000-0000-4000-8000-000000000001",
    "run_id": "00000000-0000-4000-8000-000000000001",
    "tab_id": "00000000-0000-4000-8000-000000000001",
    "workspace_id": "00000000-0000-4000-8000-000000000001",
  },
  "name_result": null,
  "operation_id": "00000000-0000-4000-8000-000000000001",
  "phase": "ready",
  "reason": null,
}

+ Received:
null

 ❯ tests/graph-pane-operation.test.ts:45:34
     43|     const owner=new GraphPaneOperations(transport,()=>{});
     44|     await owner.add(request,()=>true);await owner.refresh(()=>true);
     45|     expect(owner.value?.receipt).toEqual(latest);
       |                                  ^
     46|     expect(owner.value?.unknown).toBe(false);
     47|   });

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[2/3]⎯

 FAIL  tests/graph-pane-operation.test.ts > graph pane operation ownership > adopts a later current attempt after another session continued twice
AssertionError: expected { …(7) } to deeply equal { …(7) }

- Expected
+ Received

  {
-   "attempt": 3,
+   "attempt": 1,
    "boot_id": "00000000-0000-4000-8000-000000000001",
    "location": {
      "pane_id": "00000000-0000-4000-8000-000000000001",
-     "run_id": "00000000-0000-4000-8000-000000000001",
+     "run_id": null,
      "tab_id": "00000000-0000-4000-8000-000000000001",
      "workspace_id": "00000000-0000-4000-8000-000000000001",
    },
    "name_result": null,
    "operation_id": "00000000-0000-4000-8000-000000000001",
-   "phase": "ready",
-   "reason": null,
+   "phase": "start_failed",
+   "reason": "start_failed",
  }

 ❯ tests/graph-pane-operation.test.ts:53:34
     51|     const owner=new GraphPaneOperations(transport,()=>{});
     52|     await owner.add(request,()=>true);await owner.refresh(()=>true);
     53|     expect(owner.value?.receipt).toEqual(latest);
       |                                  ^
     54|   });
     55|   it('never discards a known pane or regresses a terminal phase',()=>{

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[3/3]⎯


 Test Files  1 failed (1)
      Tests  3 failed | 4 passed (7)
   Start at  07:21:29
   Duration  205ms (transform 76%, import 12%, tests 8%, worker 3%)


```

## T2 Web初回通過

`web-graph-pane-t2-web-v3`: exit0、11.339秒。vue-tsc/Vite/配信asset生成がPASS、対象Vitest3ファイル186件PASS、failed/skipped0。修正前のowner3FAILもPASSへ変わった。独立R2で新addの送信予約中に旧結果を操作できる競合1件が検出され、追加対応中。TUIの変更はなく30PASSを再実行しない。
- `web-graph-pane-t2-fmt-v1`: cargo fmt -- --check exit0、3.828秒。

## T2 Web送信予約の修正前再現

`web-graph-pane-t2-web-reservation-red-v1`: exit1、0.589秒。owner9件中、旧結果あり/なしの予約待ち2件が狙ったassertionでFAIL、既存7件PASS。修正前の生出力、元bytes/modeはprivate t2-reservation-before-fixへ保存。

```text
RUN --dir web exec vitest run tests/graph-pane-operation.test.ts

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/graph-pane-operation.test.ts (9 tests | 2 failed) 10ms
   ❯ graph pane operation ownership (9)
     ✓ retains an attempted unknown and does not retry mutation on readback 2ms
     ✓ latches uncertain continue despite an old failure readback 0ms
     ✓ unlocks only a correlated busy rejection 0ms
     ✓ reports a new add that was not submitted while keeping the previous result 0ms
     × reserves the owner while a new add waits to send, retaining the old result 4ms
     × reserves an empty owner while the first add waits to send 1ms
     ✓ recovers the latest attempt when the first add reply was lost 0ms
     ✓ adopts a later current attempt after another session continued twice 0ms
     ✓ never discards a known pane or regresses a terminal phase 0ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 2 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/graph-pane-operation.test.ts > graph pane operation ownership > reserves the owner while a new add waits to send, retaining the old result
AssertionError: expected false to be true // Object.is equality

- Expected
+ Received

- true
+ false

 ❯ tests/graph-pane-operation.test.ts:57:28
     55|     const dispatched=calls, continued=continues;
     56|     release(); await Promise.all([waiting,duplicate]);
     57|     expect(busyDuringWait).toBe(true);
       |                            ^
     58|     expect(dispatched).toBe(2);
     59|     expect(continued).toBe(0);

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/2]⎯

 FAIL  tests/graph-pane-operation.test.ts > graph pane operation ownership > reserves an empty owner while the first add waits to send
AssertionError: expected 2 to be 1 // Object.is equality

- Expected
+ Received

- 1
+ 2

 ❯ tests/graph-pane-operation.test.ts:72:24
     70|     const dispatched=calls;
     71|     release();await Promise.all([first,second]);
     72|     expect(dispatched).toBe(1);
       |                        ^
     73|     expect(owner.value).toBeNull();
     74|   });

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[2/2]⎯


 Test Files  1 failed (1)
      Tests  2 failed | 7 passed (9)
   Start at  07:24:35
   Duration  209ms (transform 78%, import 12%, tests 8%, worker 2%)


```

## T2送信予約修正後

`web-graph-pane-t2-web-v4`: exit0、10.389秒。Webビルド（vue-tsc/Vite/配信assets）PASS、変更したowner試験10件PASS、failed/skipped0。予約待ちの2件とclear後の新予約を旧finallyが解除しない試験を含む。無変更のclient175件/型・結果4件はv3のPASSを参照し再実行していない。Web unique189件、Rust unique61件、workの限定確認は計250 unique。正式受入・全ACの達成は結合とfresh finalの後に判定する。

T2の配信assetsはv4の実ビルド生成物をsourceコミット後の追随コミットで含める。JS/CSSともtrackedであり、未反映をrootが差分で検出した。生成済みbytesを維持し、同じビルドや175件を繰り返さず正式固定候補へ使う。

## T3準備と固定候補

- `web-graph-pane-t3-static-v1`: exit0、0.848秒。変更Python2本のcompile、smokeのsh -n、Playwrightの3件検出がPASS。--listのみでありブラウザ実行/正式合格ではない。
- `web-graph-pane-shipping-v1`: exit0、156.042秒。08a9bf18からrelease/lockedのsodaとsodactlをビルド。実行前後のcrates/web/src/web/distの不変更を確認。T3の独立したtests/docs/scripts準備と並行したが製品ソースには書いていない。
- 固定候補はprivate web-graph-pane-create-primary/candidate-v1/manifest.jsonの5ファイル（Soda/CLIと配信index/JS/CSS）。build_headは08a9bf18。正式HEADがT3コミットになる場合も製品範囲の同一性を照合し、fixtureだけの差のためにビルドを繰り返さない。

T3は実行準備まで完了。実TTYの起動失敗後の同pane続行、Qwen追加/監督、配信ブラウザ3件は次の正式smokeで実行する。shell追加の欄数と順はT2で変わらず、既存shell専用fixtureの変更は不要と実物で確認した。

## cross 最新結果の修正前再現

`web-graph-pane-cross-latest-red-v1`: exit101、38.691秒。新しい試験1件が、中間観測を省いた正当な最新attemptの採用assertionでFAIL。コンパイルエラーではない。製品修正前に記録。

```text
running 1 test
test connection::tab::graph::tests::newer_attempt_readback_accepts_unseen_settlement_but_preserves_known_identity ... FAILED

failures:

---- connection::tab::graph::tests::newer_attempt_readback_accepts_unseen_settlement_but_preserves_known_identity stdout ----

thread 'connection::tab::graph::tests::newer_attempt_readback_accepts_unseen_settlement_but_preserves_known_identity' (4091997) panicked at crates/tui/src/connection/tab/graph.rs:543:9:
assertion failed: receipt_advances(&starting, &newer)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    connection::tab::graph::tests::newer_attempt_readback_accepts_unseen_settlement_but_preserves_known_identity

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 432 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

## cross修正後

`web-graph-pane-cross-latest-green-v1`: exit0、40.923秒。変更したTUI connectionの8件と利用側フォーム14件がPASS、failed/ignored0。fmt checkもPASS。修正前の最新readback試験1件がPASSへ変わり、既知pane/run/名前と古い応答の拒否を維持した。無変更のサーバー/Webとグラフ描画/窓は再実行しない。uniqueはRust62+Web189=251件。coverageは12/12、task3、gaps0で維持。

## 正式smoke R1 — 失敗の証跡

以下の貼付けは行末の空白だけを除去し、完全なbytesはSHA付きのimmutable logへ保持している。

`web-graph-pane-formal-v1`: bbb9ff99/固定candidate-v2、exit4、140.438秒。実UIDのTTY2群とbrowser自動名/競合1件PASS。browserの対象変更（タブselectを見つけられず90秒）と同pane続行後の端末出力（xtermツリーが見つからず）2件FAIL。製品/fixtureどちらの問題かはまだ未確定で、修正前に記録する。config元bytes/mode・固定5ファイル・root/WT同HEAD・製品source/WT trackedの不変更はfinally検査PASS。pnpmのsymlink依存検査warning後にも実Playwright3件を実行しており、このwarningを実行済みの代替にしていない。生出力:

```text
smoke: 20261204-native-web-graph-pane-create
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --graph-pane-create
ok actual graph pane identity
ok isolated engine in real PTY: failed start then continue same pane, run and supervisor
ok actual graph pane identity
ok actual TUI cancel, target refresh, Qwen review, spawn, supervisor and observation
? Verifying lockfile against supply-chain policies (111 entries)...
Update available! 12.10.1 → 12.26.0.
Changelog: https://pnpm.io/v/12.26.0
To update, run: curl -fsSL https://get.pnpm.io/install.sh | sh -
✓ Lockfile passes supply-chain policies (111 entries in 989ms)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashitsu-local-work-smoke-
      dec04/web/node_modules": workspace hoist directory is not a real
      directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 3 tests using 1 worker

[1/3] tests/graph-pane-create.spec.ts:24:1 › target, cancellation, names, supervisor, reconnect and saved pane
  1) tests/graph-pane-create.spec.ts:24:1 › target, cancellation, names, supervisor, reconnect and saved pane

    Test timeout of 90000ms exceeded.

    Error: locator.selectOption: Test timeout of 90000ms exceeded.
    Call log:
      - waiting for getByRole('dialog', { name: /^(ペインを追加|追加内容の確認|追加の結果)$/ }).getByLabel('タブ', { exact: true })


      31 |  await expect(page.locator(`#tab-${target.tab_id}`)).toBeVisible();await open(page);
      32 |  const initialOptions=sent(wire,'graph_pane_options').length;
    > 33 |  await form(page).getByLabel('タブ',{exact:true}).selectOption(target.tab_id);
         |                                                 ^
      34 |  await expect.poll(()=>sent(wire,'graph_pane_options').length).toBeGreaterThan(initialOptions);
      35 |  await expect(form(page).getByLabel('種類')).toBeEnabled();
      36 |  await form(page).getByLabel('種類').selectOption('qwen');await form(page).getByLabel('ペイン表示名').fill('EXPLICIT_PANE');
        at /workspaces/sodashitsu-local-work-smoke-dec04/web/tests/graph-pane-create.spec.ts:33:49

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/graph-pane-create-target-c-0777f-or-reconnect-and-saved-pane/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/graph-pane-create-target-c-0777f-or-reconnect-and-saved-pane/error-context.md


[2/3] tests/graph-pane-create.spec.ts:61:1 › definite failed start continues once in the same pane
  2) tests/graph-pane-create.spec.ts:61:1 › definite failed start continues once in the same pane ──

    Error: expect(locator).toContainText(expected) failed

    Locator: locator('.pane-surface[data-active=true]').locator('.xterm-accessibility-tree')
    Expected substring: "GRAPH_ENGINE_STARTED"
    Timeout: 8000ms
    Error: element(s) not found

    Call log:
      - Expect "toContainText" locator('.pane-surface[data-active=true]').locator('.xterm-accessibility-tree') with timeout 8000ms
      - waiting for locator('.pane-surface[data-active=true]').locator('.xterm-accessibility-tree')


      65 |  const first=(await state(page,soda)).snapshot.workspaces[0]!.tabs.flatMap(t=>t.panes).filter(p=>p.label==='RETRY_PANE');expect(first).toHaveLength(1);expect((await status(page,soda,first[0]!.id)).run_id).toBeNull();
      66 |  await symlink('/bin/sh',join(soda.directory,'engine-interpreter'));await button(page,'起動を続ける').click();await expect(form(page)).toContainText('起動: OS 起動済み');expect(sent(wire,'graph_pane_continue')).toHaveLength(1);expect(sent(wire,'graph_pane_add')).toHaveLength(1);
    > 67 |  const after=(await state(page,soda)).snapshot.workspaces[0]!.tabs.flatMap(t=>t.panes).filter(p=>p.label==='RETRY_PANE');expect(after.map(p=>p.id)).toEqual([first[0]!.id]);await button(page,'端末を開く').click();await expect(activePane(page)).toHaveAttribute('data-pane-id',first[0]!.id);await expect(output(page)).toContainText('GRAPH_ENGINE_STARTED');
         |                                                                                                                                                                                                                                                                                                                       ^
      68 | });
      69 |
      70 | test('automatic names remain distinct and a conflicting explicit name is rejected',async({page,soda})=>{
        at /workspaces/sodashitsu-local-work-smoke-dec04/web/tests/graph-pane-create.spec.ts:67:311

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/graph-pane-create-definite-7017e-inues-once-in-the-same-pane/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/graph-pane-create-definite-7017e-inues-once-in-the-same-pane/error-context.md


[3/3] tests/graph-pane-create.spec.ts:70:1 › automatic names remain distinct and a conflicting explicit name is rejected
  2 failed
    tests/graph-pane-create.spec.ts:24:1 › target, cancellation, names, supervisor, reconnect and saved pane
    tests/graph-pane-create.spec.ts:61:1 › definite failed start continues once in the same pane ───
  1 passed (2.0m)
smoke: fail (exit 1)
formal checks: root/WT same committed HEAD, product closure unchanged, fixed five artifacts, original config restored

```

## 正式R1の原因切り分け

`web-graph-pane-runtime-diagnosis-v1`: exit0、8.265秒。rootが隔離Chromiumの同じlabel/select構造で getByLabel完全一致0件・combobox1件を確認し、case1のfixture指定を誤りと確定。同じshebang/私有interpreter/Codex actorの実PTYは、続行後にstatus runningへ移り7秒間exitなし、receipt Ready attempt2（命名Unobserved）を確認した。診断は受入試験の代わりには数えない。

rootがClient.reconcile（entry未作成時だけstatus取得）、refreshState（構成だけ）、selectGraphPane（構成照合後viewを再利用）を直読。失敗時に作られた可視entryのnot_runningが続行後にも残ることを確認した。修正は既存refreshPane/reconcileをグラフから端末を開く前に対象・物理接続scope付きで使うもの。元の実DOM出力assertionを保ち、追加のHTTP running確認を画面合格の代替にしない。

## 状態キャッシュ修正の限定確認

`web-graph-pane-status-refresh-green-v1`: exit0、10.938秒。Web build（vue-tsc/Vite/assets）と変更したclient177件がPASS、failed/skipped0。停止cacheから実際のstatus GETを2回目に行って新runをsubscribeする試験と、失効scopeでは追加IOしない試験を含む。owner10件/型4件とRust62件は無変更の既通過結果を再利用し、限定確認uniqueは253件。正式R1の実DOM出力FAILの修正合否は、次の失敗browser2件の正式再実行で判定する。

## 正式smoke R2 — 失敗の証跡

`web-graph-pane-formal-v2`: 8925cbbb/固定candidate-v3、exit4、27.969秒。失敗したbrowser2件だけを実行し、同pane続行後の実DOM端末出力はPASS。残るtarget/reconnectケースは、正しい入力先を選んだ後の空の端末に入力markerが出ずFAIL。生ログ・画像をprivate formal-v2-artifacts/browserへ保存し修正前に記録。config/HEAD/固定物/製品不変更のfinally検査PASS。

```text
smoke: 20261204-native-web-graph-pane-create
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/web-graph-pane-create-primary/candidate-v3/soda /home/asaomaro/.cache/node/corepack/v1/pnpm/12.10.1/pnpm-native --dir web exec playwright test --config playwright.config.ts graph-pane-create.spec.ts --grep 'target, cancellation|definite failed'
? Verifying lockfile against supply-chain policies (111 entries)...
Update available! 12.10.1 → 12.26.0.
Changelog: https://pnpm.io/v/12.26.0
To update, run: curl -fsSL https://get.pnpm.io/install.sh | sh -
✓ Lockfile passes supply-chain policies (111 entries in 1.1s)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashitsu-local-work-smoke-
      dec04/web/node_modules": workspace hoist directory is not a real
      directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 2 tests using 1 worker

[1/2] tests/graph-pane-create.spec.ts:24:1 › target, cancellation, names, supervisor, reconnect and saved pane
  1) tests/graph-pane-create.spec.ts:24:1 › target, cancellation, names, supervisor, reconnect and saved pane

    Error: expect(locator).toContainText(expected) failed

    Locator: locator('.pane-surface[data-active=true]').locator('.xterm-accessibility-tree')
    Expected substring: "GRAPH_PANE_OUTPUT"
    Received string:    "                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          "
    Timeout: 8000ms

    Call log:
      - Expect "toContainText" locator('.pane-surface[data-active=true]').locator('.xterm-accessibility-tree') with timeout 8000ms
      - waiting for locator('.pane-surface[data-active=true]').locator('.xterm-accessibility-tree')
        4 × locator resolved to <div role="list" class="xterm-accessibility-tree">…</div>
          - unexpected value "                                           "
        2 × locator resolved to <div role="list" class="xterm-accessibility-tree">…</div>
          - unexpected value "                 "
        14 × locator resolved to <div role="list" class="xterm-accessibility-tree">…</div>
           - unexpected value "                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          "


      54 |  await button(page,'閉じる').click();await graph(page).getByRole('button',{name:'閉じる',exact:true}).click();const welcomes=wire.received.filter(f=>f.event==='welcome').length;disconnect!();await expect.poll(()=>wire.received.filter(f=>f.event==='welcome').length).toBeGreaterThan(welcomes);await expect(page.locator('.connection')).toHaveText('接続済み');
      55 |  await page.getByRole('button',{name:'連携グラフ',exact:true}).click();await graph(page).getByRole('button',{name:'追加の結果',exact:true}).click();await expect(form(page)).toContainText('起動: OS 起動済み');expect(sent(wire,'graph_pane_add')).toHaveLength(mutations+1);
    > 56 |  await button(page,'端末を開く').click();await expect(activePane(page)).toHaveAttribute('data-pane-id',child.id);await input(page).pressSequentially('GRAPH_PANE_OUTPUT');await input(page).press('Enter');await expect(output(page)).toContainText('GRAPH_PANE_OUTPUT');
         |                                                                                                                                                                                                                                  ^
      57 |  await page.getByRole('button',{name:'連携グラフ',exact:true}).click();await graph(page).getByRole('button',{name:'追加の結果',exact:true}).click();await button(page,'新しい追加').click();await expect(form(page).getByLabel('ペイン表示名')).toHaveValue('');await button(page,'取消').click();expect(sent(wire,'graph_pane_add')).toHaveLength(mutations+1);
      58 |  await soda.stop();await soda.start(env);await page.goto(soda.url);await expect(page.locator('.connection')).toHaveText('接続済み');const restored=await state(page,soda);expect(restored.snapshot.workspaces[0]!.tabs.find(t=>t.id===target.tab_id)!.panes.filter(p=>p.id===child.id)).toHaveLength(1);expect((await status(page,soda,child.id)).run_id).not.toBe(run);
      59 | });
        at /workspaces/sodashitsu-local-work-smoke-dec04/web/tests/graph-pane-create.spec.ts:56:226

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/graph-pane-create-target-c-0777f-or-reconnect-and-saved-pane/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/graph-pane-create-target-c-0777f-or-reconnect-and-saved-pane/error-context.md


[2/2] tests/graph-pane-create.spec.ts:61:1 › definite failed start continues once in the same pane
  1 failed
    tests/graph-pane-create.spec.ts:24:1 › target, cancellation, names, supervisor, reconnect and saved pane
  1 passed (26.1s)
smoke: fail (exit 1)
formal checks: root/WT same committed HEAD, product closure unchanged, fixed five artifacts, original config restored

```

rootがTerminalPane.focusのpainted条件、初回描画までdisableStdinとなる設定と、既存graph-localの入力前toBeFocused待ちを直読。新fixtureのdata-pane-id確認だけではfirstpaintを待たずpressSequentiallyが早すぎるため、製品の入力保護を維持し、端末が自分でfocusを戻したことを待ってから入力する。人工sleepや強制focusは使わない。

R2後の修正はfixtureだけ。端末選択ID→自然なfocus（初回描画）→現在pane/runへの実入力frame→実DOM出力の連言を確認し、最初からそれらを待つ既存graph-localの手順へ揃えた。初回描画前の安全な入力拒否を、試験のために緩めていない。

## 起動確認 — 正式R3と最終集計

`web-graph-pane-formal-v3`: df3e5de8/固定candidate-v3、exit0、11.87秒。残るbrowser target/reconnect/restart 1件PASS。製品は8925cbbbから不変更でfixtureだけを更新した。R1のTTY2群とbrowser auto/競合、R2の同pane続行browserが通過済みで、R3と合わせ全5論理ケースがPASS。253の単体・契約試験と合わせ258論理確認（失敗/skip0、過去の失敗は上記履歴）。

```text
smoke: 20261204-native-web-graph-pane-create
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/web-graph-pane-create-primary/candidate-v3/soda /home/asaomaro/.cache/node/corepack/v1/pnpm/12.10.1/pnpm-native --dir web exec playwright test --config playwright.config.ts graph-pane-create.spec.ts --grep 'target, cancellation'
? Verifying lockfile against supply-chain policies (111 entries)...
Update available! 12.10.1 → 12.26.0.
Changelog: https://pnpm.io/v/12.26.0
To update, run: curl -fsSL https://get.pnpm.io/install.sh | sh -
✓ Lockfile passes supply-chain policies (111 entries in 945ms)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashitsu-local-work-smoke-
      dec04/web/node_modules": workspace hoist directory is not a real
      directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 1 test using 1 worker

[1/1] tests/graph-pane-create.spec.ts:24:1 › target, cancellation, names, supervisor, reconnect and saved pane
  1 passed (10.1s)
smoke: pass (exit 0)
formal checks: root/WT same committed HEAD, product closure unchanged, fixed five artifacts, original config restored

```

## 受け入れ基準ごとの最終判定

| AC | 判定・証拠 |
|---|---|
| AC1 | PASS: R3配信DOMの追加先変更と新options frame、取消後の再取得。 |
| AC2 | PASS: R3明示worker、R1 browserのqwen-1/qwen-2と明示競合の無作成、protocol/名前所有試験。 |
| AC3 | PASS: R3最終確認からadd frame一件・OS起動/監督/名前の実表示、R1実TTY起動/監督とshellのserver WS契約、準備完了と誤認しない文言。 |
| AC4 | PASS: R3の現在paneへ移動・実入力frameとDOM出力、R2の続行後の実DOM起動出力、既存観測でQwen確認。 |
| AC5 | PASS: R2保存後の起動失敗から同paneの明示続行、server WS監督だけの続行、owner不明latch/最新readbackと無自動再送。 |
| AC6 | PASS: protocol8/ledger10/WS所有・競合・別owner、名前予約の期限/Drop3、clientの送信前取消/送信例外と物理scope、R3閉鎖/再接続後の無重複。 |
| AC7 | PASS: R1実TTYの欄/確認/取消/同pane続行、TUI31件の契約/入力/レイアウトとserver shell実PTY、R3通常再起動でpane UUID維持・新run。 |
| AC-I1 | PASS: R3フォーム開閉/取消/再度結果表示と通常WS再接続、server受理済み所有はsocket close後も確定。 |
| AC-I2 | PASS: R3確認前取消でadd0、凍結した対象/名前/監督の表示と最終add1、TUI凍結payload。 |
| AC-I3 | PASS: R3実Tab/Shift+Tab/Space/Enter、IMEイベント模擬でEnter非抑止/Escape抑止、TUI実Esc/欄移動。 |
| AC-I4 | PASS: R3入力/確認/結果見出しと取消後のopener focus・実端末への自然なfocus、世代付きowner/取消試験。 |
| AC-I5 | PASS: R3実clipboard/wheel/IME境界でPTY frame増分0、終了後の現pane/runへの入力とDOM出力、TUI入力分離。 |

## 未検証の穴・受入範囲

今回のLinuxローカル通常Web/TUIの12ACはskip0。他OS/遠隔/専用desktopと実モデルへのログイン・モデル準備状態はrequirementsで対象外。固定名の私有Qwen/Codex actorを実PTYで起動し、OS起動と実際の現在観測を確認した。IMEはcompositionイベントの模擬で、OS IME実機を検証したとは主張しない。ページ全再読込を越えた操作結果保存は対象外、通常pane保存/復元は実再起動で確認した。

## 着地前検査

`web-graph-pane-deliver-check-v1`: exit0、0.534秒。aidev verify --strict、進捗JSONと生成Markdownの一致、前回JSONとの同一基準比較、diff checkがPASS。受入重み170683/3080、82.71128125605738%、45/67・142/225は不変更で、今回の受入根拠だけを追記した。
