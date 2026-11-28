# テスト結果: 選択SSH先のGit閲覧

## T1: Bの認可・PJ・Git子の所有

- source/tests固定後のrelease server test binaryを保存。同じbinaryでbridgeの新規3件、git_history44件、HTTP Git6件成功。名前の集合で重複を除くと51件（フィルターの53件を単純加算しない）。各実行0 failed/0 ignored。全server1435件を実行したとは主張しない。
- 実Gitの四種類の結果、通常HTTP routerの四成功と別role拒否、bridge資格単体・別actor/role・別runtimeの拒否、detach中の子回収と二枠・同realm resumeのfresh read、PJ epoch変更を確認した。通常localやoperatorの関連Git試験も同じbinaryで成功。
- binary `.git/aidev-notification-fixtures/remote-git-t1/server-tests` SHA256 `795ea5ddb65cb99e376a6073037ad343616262ec73989119eeecf7b0e450804a`（root再計算一致）。rawは同dirの `bridge-final.log` / `git-history-final.log` / `http-final.log` / `final-rebuild.log` / `fmt.log`。`cargo fmt -- --check` と製品sourceの `git diff --check` 成功。既存release targetだけを使用。
- 初期のcompileは型確認用。実子・repo・HTTPの試験をまとめた後のbuildでHTTP試験1件が失敗した。共通json_postのHostはbridge用machine.invalidで、通常routerの許可authorityと一致していなかった。試験helperだけを実fixtureのauthorityへ合わせ、製品のorigin/Host検査は維持した。修正後の新binaryで成功した。試験コードの是正であり、製品の回帰を修正した負対照とは扱わない。

### 失敗の証跡

```text

running 3 tests

thread 'runtime::bridge::service_tests::git_owner::git_bridge_owner_requires_current_matching_terminal_actor' (2002153) panicked at crates/server/src/runtime/bridge/service_tests/git_owner.rs:129:9:
assertion failed: git_http(&shared, actor.clone(), path,
            &body.to_string()).await.starts_with("HTTP/1.1 200")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::bridge::service_tests::git_owner::git_bridge_owner_requires_current_matching_terminal_actor ... FAILED
test runtime::bridge::service_tests::git_owner::bridge_git_discards_result_after_project_epoch_changes ... ok
test runtime::bridge::service_tests::git_owner::bridge_git_child_is_reaped_on_detach_and_resume_has_fresh_ownership ... ok

failures:

failures:
    runtime::bridge::service_tests::git_owner::git_bridge_owner_requires_current_matching_terminal_actor

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 1432 filtered out; finished in 0.28s

```

### 修正後

```text

running 3 tests
test runtime::bridge::service_tests::git_owner::bridge_git_discards_result_after_project_epoch_changes ... ok
test runtime::bridge::service_tests::git_owner::bridge_git_child_is_reaped_on_detach_and_resume_has_fresh_ownership ... ok
test runtime::bridge::service_tests::git_owner::git_bridge_owner_requires_current_matching_terminal_actor ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 1432 filtered out; finished in 0.52s

```

## 受け入れと起動確認の未完範囲

T1はB内部の通常Git処理と認可の検証。A/Bの新しいGit allowlist・capability、HTTP完全Closeの取消伝搬、Webの接続先と復帰、配布物のE2E・固定コミットsmokeはT2〜T4/test工程で確認する。現時点でwork全体は未受入。B各要求内PJ epochとWebが観測する更新の保証範囲はdesign/D2に従い、要求間の不可視ABAやinode連続性は証明しない。

## T2途中: Web機能広告と実muxの取消

Web能力型とtransportの対象unit20件成功（2ファイル、raw remote-git-t2-ui/vitest.log）。配布distはまだ更新していない。T2全体は未完了。

最初のbaseline buildは最終write_stdinのmetadataを取り落として終了コードを確認できず、出力binaryもT1時点のままだったため成功にも負対照にも数えない。raw baseline-build.logは不完全な観測として保持。rootのread-only診断では/proc/vmstatのoom_killは0で、メモリ不足を原因とは断定しない。専用exitファイルを付けた同sourceの再実行はexit0（5m05s）、新binaryを保存。

最初の実mux試験はexit101。HalfClose後のHTTP200と同じactorの別チャネルのHTTP200は成功し、shutdown後にstreamをdropして2秒内に子が回収されない点で失敗した。~~完全Close後の観測~~という当初の解釈はD7で否定された。試験はrelease・connection/fixture回収を済ませてからassertし、稼働中の実サービスへ触れていない。無効なbaseline binaryも履歴として保存しSHA256は `a14ff8df9729b0dbe2a9c6055e74dd31f1db44e518f3b825a714644d58cc0011`。

```text

running 1 test

thread 'runtime::bridge::service_tests::git_mux::git_mux_half_close_and_full_close_reap_the_real_child' (2062711) panicked at crates/server/src/runtime/bridge/service_tests/git_mux.rs:90:5:
full close did not reap child before deadline
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::bridge::service_tests::git_mux::git_mux_half_close_and_full_close_reap_the_real_child ... FAILED

failures:

failures:
    runtime::bridge::service_tests::git_mux::git_mux_half_close_and_full_close_reap_the_real_child

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1435 filtered out; finished in 2.30s

```

当初は完全Closeの観測と解釈したが、後のD7でshutdown後のdropだけでは完全取消が送られないと判明した。この2秒の失敗は完全Closeの負対照として無効であり、結論から除外する。生出力は試験の前提誤りの証跡として保持する。実際のA取消と同じabort_unsent→dropへ試験を修正し、watcherの要否を再測定する。Aのobserver drop、機能広告・中継と配布WebもT2〜T4で確認する。

### T2 R1修正の負対照・復元

独立点検で、先行closed確認後かつOPEN future初poll前の取消を知りながら、そのcleanupで初めてOPENを起動するshould1件を指摘。決定的なbefore_open_pause試験を残し、実productionの未pollガードだけを旧条件へ戻してexit101を確認した。誤って出たOPENはOpened/Closedまで応答・回収してから失敗を判定している。

```text

running 1 test

thread 'runtime::machines::scope::tests::git_relay_dropped_observer_before_dispatch_never_opens' (2094949) panicked at crates/server/src/runtime/machines/scope/tests.rs:2338:5:
observer drop before first poll emitted OPEN
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::git_relay_dropped_observer_before_dispatch_never_opens ... FAILED

failures:

failures:
    runtime::machines::scope::tests::git_relay_dropped_observer_before_dispatch_never_opens

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1443 filtered out; finished in 0.22s

```

修正source復元cmp exit0、proxy.rsのSHA256は `f398b9325f3a13ba42868b6ae9f62a9f2d8f3bbe08a627bb26b76d3c246a2c0e` で保存proxy-fixed.rsと一致。負側binary r1-negative-testsとraw/exitファイルを保持。T2独立第2回は静的指摘0件。修正後のpositive結果は次に確認する。

途中の型検査exit101はdispatchのpath借用をWS header可変操作後まで保持したE0502。Git判定を借用直後に移す最小修正を行った。さらにR1修正が必要になったため、自分の中間buildだけをSIGINTしてexit130とcargo/rustc収束を確認し、ソース修正後に最終buildへまとめた。130は意図したビルド中止であり製品の不具合や成功件数には数えない。稼働中の製品・他ジョブは不変更。

型検査の生出力（raw final-build.log、exitはfinal-build.exit）:

```text
error[E0502]: cannot borrow `request` as mutable because it is also borrowed as immutable
   --> crates/server/src/runtime/bridge/dispatch.rs:211:32
    |
192 |     let uri = request.uri();
    |               ------- immutable borrow occurs here
...
211 |         if let Some(managed) = request.headers_mut().remove(MANAGED_HEADER) {
    |                                ^^^^^^^^^^^^^^^^^^^^^ mutable borrow occurs here
...
229 |         && http::git_body_limit(path).is_some();
    |                                 ---- immutable borrow later used here

error[E0502]: cannot borrow `request` as mutable because it is also borrowed as immutable
   --> crates/server/src/runtime/bridge/dispatch.rs:217:13
    |
192 |     let uri = request.uri();
    |               ------- immutable borrow occurs here
...
217 |             request.extensions_mut().insert(mode);
    |             ^^^^^^^^^^^^^^^^^^^^^^^^ mutable borrow occurs here
...
229 |         && http::git_body_limit(path).is_some();
    |                                 ---- immutable borrow later used here

error[E0502]: cannot borrow `request` as mutable because it is also borrowed as immutable
   --> crates/server/src/runtime/bridge/dispatch.rs:219:41
    |
192 |     let uri = request.uri();
    |               ------- immutable borrow occurs here
...
219 |         match PreviewOrigin::take_relay(request.headers_mut()) {
    |                                         ^^^^^^^^^^^^^^^^^^^^^ mutable borrow occurs here
...
229 |         && http::git_body_limit(path).is_some();
    |                                 ---- immutable borrow later used here

error[E0502]: cannot borrow `request` as mutable because it is also borrowed as immutable
   --> crates/server/src/runtime/bridge/dispatch.rs:221:17
    |
192 |     let uri = request.uri();
    |               ------- immutable borrow occurs here
...
221 |                 request.extensions_mut().insert(origin);
    |                 ^^^^^^^^^^^^^^^^^^^^^^^^ mutable borrow occurs here
...
229 |         && http::git_body_limit(path).is_some();
    |                                 ---- immutable borrow later used here

warning: use of deprecated method `std::sync::atomic::Atomic::<usize>::fetch_update`: renamed to `try_update` for consistency
   --> crates/server/src/runtime/terminal_files/opener.rs:117:14
    |
117 |             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |              ^^^^^^^^^^^^
    |
    = note: `#[warn(deprecated)]` on by default
help: replace the use of the deprecated method
    |
117 -             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
117 +             .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |

For more information about this error, try `rustc --explain E0502`.
warning: `sodashitsu-server` (lib test) generated 1 warning
error: could not compile `sodashitsu-server` (lib test) due to 4 previous errors; 1 warning emitted
```

### D7/D8: 正しい完全取消による再測定

試験を実際のA取消と同じabort_unsent→dropに直し、追加watcherだけを無効にした実sourceでbuild exit0。実muxのHalfClose正常応答、完全取消後の実子reap・枠復帰、同じactorの別チャネルの継続がexit0（0.14秒）だった。

```text

running 1 test
test runtime::bridge::service_tests::git_mux::git_mux_half_close_and_full_close_reap_the_real_child ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1443 filtered out; finished in 0.28s

```

同じ保存binaryでの追加確認5回も成功（fullclose-repeat.log）。この結果から不要なCloseObserver/Git専用HTTP selectを撤去し、既存IOを使う最終候補をbuildする。T2のA側observer取消と未pollガードは別の必要な修正として維持する。先行positiveではGit範囲67 pass/1 fail/1 ignoredだったが、失敗は完全取消未送信の試験条件であり、この旧失敗を製品の完全Close不具合とは数えない。ignoredは git_publication_mcp_preserves_rpc_id_before_and_after_partial_write（SODA_TEST_SODACTL_BINに現行配布CLIを指定する必要）で、T4配布build後へ引き継ぐ。

## T2最終候補: 既存IOとGit限定A取消

- final-candidate-build exit0（3m42s）。保存binary final-tests SHA256 `6ecac0b0de0d4b0790cdd425685ed42171dbd88be1d675e7846d0a793ad9dbcd`、root再計算一致。proxy固定source SHAはR2点検時のf398b9325f3a13ba42868b6ae9f62a9f2d8f3bbe08a627bb26b76d3c246a2c0eと同じ。
- 同binaryの final-git68件/1 ignored、final-bridge63件、final-relay9件、final-proxy3件、final-existing-proxy4件は全てfailed0。名前の集合で重複を除くserver137件。machines wire integration11件、T2 Web unit20件と合わせT2関連168件成功。machinesのlib単独0件を成功へ水増ししない。rawは同dir final-{git,bridge,relay,proxy,existing-proxy}.log とwire-tests.log、Webはremote-git-t2-ui/vitest.log。
- 実完全取消（abort_unsent→drop）の子回収・枠復帰・別チャネル継続、正常HalfClose、OPEN未poll/発行済/active時のobserver drop、機能欠落preflight・四要求・既知エラーと上限を確認した。CloseObserverは撤去され、Bは既存IOを使用する。未poll競合の修正前実行失敗と修正後成功を確認。
- 1 ignored: runtime::machines::scope::tests::machine_launch::operator_git_publication::git_publication_mcp_preserves_rpc_id_before_and_after_partial_write。現行SODA_TEST_SODACTL_BINが必要。T4配布build後に引継ぎ、成功件数には含めない。fmt/diff checkは成功。

T2は実装・関連試験と独立点検を完了。T3の画面接続、T4の配布Web・実OpenSSHの一連操作、固定commit smokeとfresh finalは引き続き未完了。

## T3: Webの接続所有と再接続時の機能情報

- client unit168件、transport unit10件成功。Git DOM既存12件と追加capability2件が成功（追加前12件と追加後2件の別実行）。全Web buildと実SSH/PTYはT4へ残す。raw: `.git/aidev-notification-fixtures/remote-git-t3-ui/`。
- `currentPaneStatus`はlocal既定を維持しremoteでは捕捉した接続を使う。所有失効の5 errorは古い結果を消去し、busy/unavailable/limitでは有効なsnapshotを保持する。機能情報はcurrent binding→App ref→WorkspaceSession computedで反映。同じconnectionで未採用の広告は反映しない。
- 独立T3点検R1/R2とも指摘0。R1後rootで発見したcomputedとApp受渡しの問題を追加修正してR2へ含めた。修正前条件だけを戻した3負対照は各1件のassert失敗を生ログで確認。負対照プロセス単独exitは未回収につき不明。rootで固定版との復元cmp3ファイルを個別実行し全てexit0。

```text
Error: expect(locator).toContainText(expected) failed
Locator: getByRole('dialog')
Expected substring: "対象の接続"
Received string:    "プロジェクトの Git閉じるプロジェクト: /project履歴変更更新Git を読み取れませんでした（file_stale）。一覧に戻るコミット aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
```

```text
Error: expect(locator).toHaveCount(expected) failed
Locator:  locator('[data-git-opener]')
Expected: 0
Received: 1
```

```text
Error: expect(locator).toHaveCount(expected) failed
Locator:  locator('[data-git-opener]')
Expected: 0
Received: 1
```
