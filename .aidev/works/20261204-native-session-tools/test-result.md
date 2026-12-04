# テスト結果: 会話別メモとToDo

## 実装中の限定確認

基底HEAD `c9159def780effd02abac7c5340c53af0cb3a9b6`、実装中の差分あり。rootが私有HOME/tmp/state・実UIDで既存release targetを使用。コマンド・cwd・exit・所要時間・ログSHAは `.git/aidev-notification-fixtures/local-work-inspection-primary/session-tools-*.json`、生出力は同名 `.log` にある。

- `session-tools-protocol-v1`: exit0、11.391秒。公開DTO module固定後に `cargo check --release --locked -p sodashitsu-protocol --no-default-features --lib` と `cargo test --release --locked -p sodashitsu-protocol --features json --lib session_tools::`。正常roundtrip/余剰とnull拒否1ケースPASS。
- `session-tools-records-v1`: exit0、12.938秒。readerを固定・scoped fmt後に `cargo test --release --locked -p sodashitsu-agent-usage --lib source::todos::`、7ケースPASS。3形式、子記録、最新空、task優先/リンク/非変更、開いた記録の差替え、window/応答上限、説明の帰属を確認。公開DTOと合わせて8 unique Rust。IPCのenum追加はこの後であり、その試験の受入証拠には使わない。
- `session-tools-records-v2`: exit0、14.155秒。独立点検で判明した「認識できる最新ToDoが全て不正でも旧一覧へ戻る」実装を修正し、同じフィルターの8ケースを通過。追加fixtureで別行・同一行の最後の明示操作、一部有効な最新項目を確認。v1と重複加算せず、reader8＋DTO1の9 unique Rust。
- `session-tools-server-check-v1`: exit101、25.018秒。全production source初稿を固定・scoped fmtした後の `cargo check --release --locked -p sodashitsu-server --lib`。接続側の借用とAuthService包装に型不整合2件。サーバー試験は未実行。
- `session-tools-server-tests-v1`: exit101、243.764秒。ビルド成功後、11件中10件PASS、full-registry実WS fixtureの1件FAIL。続く内部registry試験はrunnerが失敗で停止したため未実行。上記型不整合を修正し、T1の保存・WS・自ペイン試験を追加、独立点検での購読置換修正とready待機通知のroot修正も含めてsourceを固定した。`cargo test --release --locked -p sodashitsu-server --lib session_tools` と、有界registryの `full_source_registry_replaces_the_same_id_without_retaining_aborted_tasks` を同じ候補で実行する。

## 失敗の証跡

修正前のコンパイラー出力（coding中の最初の結線確認。実行ケースの失敗ではない）：

```
error[E0308]: mismatched types
   --> crates/server/src/runtime/ws/conversation.rs:375:42
375 |     let verifier = crate::auth::verifier(lease.secret());
    |                    --------------------- ^^^^^^^^^^^^^^ expected `&Secret`, found `Secret`
help: consider borrowing here
375 |     let verifier = crate::auth::verifier(&lease.secret());

error[E0308]: mismatched types
   --> crates/server/src/runtime/ws/conversation.rs:468:29
468 |                             shared.auth.clone(),
    |                             ^^^^^^^^^^^^^^^^^^^ expected `Arc<AuthService>`, found `AuthService`
help: call `Into::into` on this expression to convert `auth::state::AuthService` into `std::sync::Arc<auth::state::AuthService>`
468 |                             shared.auth.clone().into(),

error: could not compile `sodashitsu-server` (lib) due to 2 previous errors; 5 warnings emitted
```

## 受け入れ基準ごとの判定

最終判定は末尾「正式起動 v7 と受入判定」を参照。以下の実装中・失敗各ラウンドは当時の状態と修正前の生出力として保持する。

## 起動確認（smoke）

正式v7 PASS。対象HEAD、配布組、生出力は末尾に記載。

## 未検証の穴

現在候補の限定試験と正式結合は完了。fresh最終R1のmust1は修正し、R2で解消・追加0を確認済み。本workの対象外である他OS・SSH中継・追加起動providerを受入済みとはしない。正式試験のskipは0。

### server-tests-v1 の実行失敗（修正前）

```
running 11 tests
test runtime::panes::hub::topology::tests::reports::session_tools_transport::full_watch_registry_still_replaces_the_existing_tools_watch ... FAILED

---- runtime::panes::hub::topology::tests::reports::session_tools_transport::full_watch_registry_still_replaces_the_existing_tools_watch stdout ----
thread 'runtime::panes::hub::topology::tests::reports::session_tools_transport::full_watch_registry_still_replaces_the_existing_tools_watch' (3827663) panicked at crates/server/src/runtime/panes/tests/pane_question_ws.rs:61:58:
called `Result::unwrap()` on an `Err` value: Error("expected value", line: 1, column: 1)

test result: FAILED. 10 passed; 1 failed; 0 ignored; 0 measured; 1549 filtered out; finished in 0.53s
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

rootがfixtureと既存WS入場規則を直読。fixtureはMAX_PANES=64件の購読を逐次即時に送る一方、通常WSは `MANAGEMENT_REQUESTS_PER_SECOND=20` で閉じる。受信helperがCloseをJSONとして読んだため上記の失敗になる。製品の上限を変えず、容量を満たす準備だけを既存rate内に間隔を置いて送る。これはブラウザの描画待ちではなく、明示された受信rateを守るfixtureの準備。成功済み10件は重複実行せず、修正fixtureと未実行の内部registry試験を確認する。

## T1の限定確認完了

- `session-tools-server-tests-v2`: exit0、225.600秒。同じproduction sourceで送信rateだけを直したfull-registry実WS1件と、未実行だった内部registry1件を確認。購読上限到達時の同ID置換、タスク実終了の回収、ready待機通知の同ID置換を通過。v1の成功10件は重複実行せず、serverは12 uniqueケースPASS。
- `session-tools-related-v1`: exit0、1.928秒。同じproduction候補で変更した共通経路の既存3ケース（source watchの併存/局所解除、会話の最終公開時の報告確認、通常pane splitの認証/run）PASS。
- `cargo fmt -- --check`: 最初は新helperとlibのmodule整列をscoped fmtへ含め忘れたためexit1。指摘された2ファイルだけをscoped fmtし再確認exit0。変更は整形のみであり、同じ成功ケースの全面再実行はしない。

T1合計はDTO1＋reader8＋server12＋共有経路3＝**24 unique RustケースPASS**。一部失敗を消さず上の生出力を保持し、現在候補の未解消失敗は0。配布用server/CLI・Web資源の固定と正式起動はT2の画面結線後に行い、ここでは受入済みとしない。T1タスク点検R1計2/R2計1とroot修正はreview.md/D4のとおりで、ready待機通知修正の独立再確認はworkのfresh最終レビューに残す。

## T2の途中確認

- `session-tools-management-v1`: exit0、12.080秒。公開共有クライアントを固定後、`cargo test --release --locked -p sodashitsu-management-client --lib` の24件PASS。変更したSocketの既定厳密性、source通知のopt-inとRPC待機中の即時callback、保存専用replyを含む。TUI本体の試験ではない。
- `session-tools-web-v1`: exit1、0.796秒。新規Vitestファイルが既存includeと異なる `web/src` に置かれ、ケースは未実行。buildもrunner停止により未実行。

```
RUN --dir web exec vitest run src/session-tools.test.ts
No test files found, exiting with code 1
filter: src/session-tools.test.ts
include: tests/*.test.ts
exclude: **/node_modules/**, **/.git/**
```

既存のunitテストrootへファイルを移しimportを直す。E2E用specとは別のファイルを使い、既存Vitest設定や検証基盤は広げない。

- `session-tools-web-v2`: exit0、16.586秒。既存test rootへ配置後のdecoder3件と、`vue-tsc --noEmit` を含むWeb buildを通過。componentの実DOM確認は正式T3に残る。
- `session-tools-cli-v1`: exit0、54.280秒。UUID正規形の補正後、DTO2件、変更した保存専用reply1件、実CLI subprocessのUnix/認証WS/引数・失敗時stdout3件PASS。DTOの以前の正常caseと管理クライアントの既実行caseは重複加算しない。
- `session-tools-tui-v1`: exit101、13.384秒。source freeze後の `cargo test --release --locked -p sodashitsu-tui --lib session_tools` が下記2件でコンパイル停止し、実行caseは0。

```
error[E0603]: struct `Owner` is private
  --> crates/tui/src/view/tab/session_tools.rs:2:31
 2 | use super::local_work::state::Owner as PaneOwner;
   |                               ^^^^^ private struct
note: the struct `Owner` is defined here
  --> crates/tui/src/view/tab/local_work/state.rs:11:1
11 | pub(super) struct Owner {

error[E0063]: missing field `session_tools_draft` in initializer of `view::tab::Signals`
  --> crates/tui/src/view/tab/machine/ownership_tests.rs:66:5
66 |     Signals {
   |     ^^^^^^^ missing `session_tools_draft`

error: could not compile `sodashitsu-tui` (lib test) due to 2 previous errors; 3 warnings emitted
```

## T2の限定確認完了

- `session-tools-tui-v2`: exit0、36.375秒。型エラー2件とR1の表示/閉鎖を修正後、TUIのsession_tools 4件PASS（draft退役/unknown、検索/順序、read保留時のclose、null/不正watch）。
- `session-tools-tui-related-v1`: exit0、0.402秒。変更した既存owner/Local workのstate4件と、共通overlay復帰/入力routeの1件PASS。
- `session-tools-web-v3`: exit0、9.721秒。R1と未編集削除の照合控え修正後のtypecheck込みbuild。
- `session-tools-web-v4`: exit0、8.817秒。明示再接続/同対象照合とreadonly baseline選択を追加後のtypecheck込みbuild。decoderは変更しておらず、既存成功3件を重複実行しない。
- `cargo fmt -- --check`: exit0。

現在までの重複を除くRustは、T1の非DTO23＋DTO2＋管理クライアント24＋実CLI3＋TUI4＋TUI関連5＝**61 uniqueケース**。Web decoder3件と現在資源のtypecheck/buildも通過。T1/T2 taskcheckの上限後の修正、Webのunknown再接続・削除控え、元のdraftと旧一覧の分離はfresh最終で独立再確認する。T3の実CLI/TTY/served browserと配布用起動は未完了であり、全ACはまだ受入済みとはしない。

## 正式起動 v1 の失敗（修正前）

HEAD `5c670e72` の別worktree、T2コードHEAD `e601a682` からbuildした同じ固定pair/資源。`session-tools-formal-v1` exit4、0.892秒。CLIの正常読取/保存/ToDoまで進み、未認証ケースのassertで停止。TTY/WSS/Webはこの正式runでは未実行。

```
smoke: 20261204-native-session-tools
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --session-tools
Traceback (most recent call last):
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 406, in <module>
    exercise_cli(soda, cli, root)
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 145, in exercise_cli
    assert result.returncode == 3 and not result.stdout and result.stderr
AssertionError
smoke: fail (exit 1)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

rootが `client::secret` を直読し、SODA_SESSION欠落は既存CLIのrequired入力不正（終了2）で、形式が正しい未登録sessionをサーバーが拒否した場合が終了3であると確認。fixtureの未認証ケースがrequired入力を省略していた。欠落2と未登録secret3を別の実CLI呼出しで確認するよう補正し、製品の共通CLI認証規約と固定binaryは変えない。失敗runを正式合格とはしない。

## 正式起動 v2 の失敗（修正前）

HEAD `1673648c` のcommitted別worktree、同じ固定pair。`session-tools-formal-v2` exit4、22.656秒。CLIの通常/自pane/拒否は進み、明示state-dir TTYの本文入力後の保存表示を観測できず停止。以降のTTYケース、WSS、browserは未実行。

```
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 165, in exercise_cli
    exercise_tty(soda, root, env, pane, received, state, explicit=True)
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 367, in exercise_tty
    key(b'\x13', 'Saved', 'save')
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
AssertionError: save: 'Saved' absent from completed screen: ['Session notes', 'pane 8acb1daa-85b7-4cca-a194-aca4f19da5fc / run 681aabe6-f38a-4fb8-9c27-5c5b72042d7d', 'line one', 'line two', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Tab fields / Ctrl+N new / Ctrl+S save / Ctrl+X delete / Ctrl+R refresh / Esc close']
smoke: fail (exit 1)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

raw TTYは `.git/aidev-notification-fixtures/session-tools-primary/formal-v2-environment/artifacts/tty-explicit/outer.bin`。rootが `session_tools.rs` と既存 `render::frame_named` を直読。本文編集時はeditor viewportが通常rowsを表示せず、Saved/Unsavedがrows側だけにあるため保存状態を見られない。本文入力後も常に見える見出し/noticeへ状態を置く製品修正を行い、保存表示の期待は弱めない。未受入の新機能で、実TTYの修正前失敗を保持する。

- `session-tools-tui-v3`: exit0、40.132秒。本文editor表示中の保存/未保存/unknown/retiredと確認noticeを実描画関数で確かめる1件を追加し、TUI session_toolsの5件PASS。見出しとrowsは同じstatus判定を使い、unknown/retiredをSavedと表示しない。既存4件は重複加算せず、Rust合計62 unique、Web decoder3件。配布Sodaを更新し、同じ実TTY保存操作を正式で確認する。

## 正式起動 v3 の失敗（修正前）

HEAD `25f67d4b`、candidate-v2。shipping-v2 exit0（125.260秒）。正式v3 exit4、23.099秒。本文編集中のSavedと削除確認・取消は通過し、削除後のSearch表示待機で停止。以降は未実行。生出力を修正前に保持する。

```
smoke: 20261204-native-session-tools
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --session-tools
Traceback (most recent call last):
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 410, in <module>
    exercise_cli(soda, cli, root)
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 165, in exercise_cli
    exercise_tty(soda, root, env, pane, received, state, explicit=True)
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 374, in exercise_tty
    frame(tty, 'Search:', log, 'delete-settled',
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: delete-settled: 'Search:' absent from completed screen: ['Session notes', 'Saved p:b3081781 r:20ddc2fe', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Tab fields / Ctrl+N new / Ctrl+S save / Ctrl+X delete / Ctrl+R refresh / Esc close']
smoke: fail (exit 1)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

- debug D1後のfixture修正: 本文クリアの実描画で削除応答完了を確認し、Tabで一覧へ戻って対象消失を確認。取消時は元本文が残ることも確認する。Python fixtureと生成するWeb actorの構文をrootで確認exit0。Web actorのJSテンプレートは実改行を生成しており修正不要。製品binary/assetsはcandidate-v2のまま。

## 正式起動 v4 の失敗（修正前）

HEAD `4f217d15`、同じcandidate-v2。exit4、12.973秒。明示TTYのCRUD/削除取消/検索/dirty保護/ToDo/閉鎖は通過。通常pane描画直後の単発入力が私有actorへ届かず停止。生出力:

```
smoke: 20261204-native-session-tools
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --session-tools
Traceback (most recent call last):
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 421, in <module>
    exercise_cli(soda, cli, root)
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 165, in exercise_cli
    exercise_tty(soda, root, env, pane, received, state, explicit=True)
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 408, in exercise_tty
    assert time.monotonic() < deadline, 'TTY input did not return to pane'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: TTY input did not return to pane
smoke: fail (exit 1)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

- v4後のfixture修正は通常入力のACK前破棄を考慮し、開始時・explicit/defaultの閉鎖後を同じ有界marker往復で確認する。overlayキー非漏洩比較はmarker送信前に維持。fixture構文exit0、製品pair不変。

## 正式起動 v5 の失敗（修正前）

HEAD `0bd5a380`、candidate-v2。exit4、7.509秒。両通常TTYと通常入力復帰は通過。続くCopilot未対応ToDoの実CLI読取がNetworkErrorで停止。再起動/WSS/browserは未実行。

```
smoke: 20261204-native-session-tools
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --session-tools
Traceback (most recent call last):
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 413, in <module>
    exercise_cli(soda, cli, root)
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 168, in exercise_cli
    exercise_unsupported(root, url, cookie, ws, cli, env, project)
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 208, in exercise_unsupported
    value = explicit_cli(cli, env, url, cookie, 'todos', pane)
            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/sessiontools_formal.py", line 54, in explicit_cli
    assert result.returncode == code, (args, result.returncode, result.stdout, result.stderr)
           ^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: (['/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/session-tools-primary/candidate-v2/sodactl', 'agent', 'todos', '7d3a46a1-d48a-4bb9-8933-fab15af3977e', '--url', 'http://127.0.0.1:42411'], 1, '', '{"error":{"message":"server request failed or response was invalid","name":"NetworkError"}}\n')
smoke: fail (exit 1)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

- debug D3後はCopilot hookにFIFOで入力し、通常watchでkind/sessionを実確認して購読解除後に実CLIを呼ぶ。構文確認exit0。隔離raw診断v2のagent_not_foundは根本原因の証拠であり、正式成功件数へ加算しない。

## 正式起動 v6 の失敗（修正前）

HEAD `669791ba`、candidate-v2。exit4、37.997秒。Python正式group（CLI/両TTY/再起動/同会話別pane/Copilot/WSS）PASS。BrowserはCRUD/ToDo/保存・削除の結果不明と明示照合/源交代の下書き保持まで通過し、閉じるlocatorが照合用内容を閉じるにも一致して停止。失敗画像・DOMは私有 `formal-v6-browser-results` に保持。pnpmの既存node_modules symlinkに対する自動install警告も生出力へ残す（Playwright自体は実行）。

```
smoke: 20261204-native-session-tools
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --session-tools
ok private CLI: authenticated UUID/prefix, own-pane notes and todos, rejection and record unchanged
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

Running 1 test using 1 worker

[1/1] tests/session-tools-ui.spec.ts:24:1 › served modal notes CRUD, draft guards, focus and live ToDo snapshots
  1) tests/session-tools-ui.spec.ts:24:1 › served modal notes CRUD, draft guards, focus and live ToDo snapshots 

    Error: locator.click: Error: strict mode violation: getByRole('dialog', { name: 'セッションのメモ', exact: true }).getByRole('button', { name: '閉じる' }) resolved to 2 elements:
        1) <button type="button" aria-label="閉じる" data-v-f9416edc="">×</button> aka getByRole('button', { name: '閉じる', exact: true })
        2) <button type="button" data-v-f9416edc="">照合用の内容を閉じる</button> aka getByRole('button', { name: '照合用の内容を閉じる' })

    Call log:
      - waiting for getByRole('dialog', { name: 'セッションのメモ', exact: true }).getByRole('button', { name: '閉じる' })


       96 |  await d.getByRole('button',{name:'再読込'}).click();await expect(d.getByRole('alert')).toContainText('元の会話を確認できません');
       97 |  await expect(d.getByLabel('メモ',{exact:true})).toHaveValue('private unsaved draft');await expect(d.getByRole('button',{name:'現在の一覧を使う'})).not.toBeVisible();
    >  98 |  page.once('dialog',dialog=>dialog.accept());await d.getByRole('button',{name:'閉じる'}).click();await expect(d).not.toBeVisible();
          |                                                                                       ^
       99 |  await opener.click();await expect(d.getByRole('button',{name:'新しいメモ'})).toBeEnabled();
      100 |  await d.getByLabel('タイトル',{exact:true}).fill('connection draft');
      101 |  disconnect!();await expect(d.getByRole('alert')).toContainText('変わりました');
        at /workspaces/sodashitsu-local-work-smoke-dec04/web/tests/session-tools-ui.spec.ts:98:87

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/session-tools-ui-served-mo-1968c-cus-and-live-ToDo-snapshots/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/session-tools-ui-served-mo-1968c-cus-and-live-ToDo-snapshots/error-context.md


  1 failed
    tests/session-tools-ui.spec.ts:24:1 › served modal notes CRUD, draft guards, focus and live ToDo snapshots 
smoke: fail (exit 1)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

## 正式起動 v7 と受入判定

HEAD `359104b3` と同じコミットの外部worktree `/workspaces/sodashitsu-local-work-smoke-dec04`、product tracked差分なし。配布組は `session-tools-primary/candidate-v2/manifest.json`（source `25f67d4b` 以降の変更はfixture/工程文書のみ）。固定Soda・CLI・埋込みWeb資源のSHAを実行前後に照合し、元configのbytes/modeを復元。`session-tools-formal-v7` exit0、37.396秒。Pythonの実CLI/両通常TTY/同会話別pane/再起動/Copilot/WSSを一group、served browser 1ケースがPASS、skip0。このラウンドで新たな失敗はない。

Rust62 unique＋Web decoder3＋正式2 group＝67。以前の成功再実行を加算しない。pnpmの依存自動確認は既存node_modules symlinkへのinstallを警告したが、既存lockfileと依存でPlaywrightの1ケースが実行・成功した。依存や配布物の更新は行っていない。

| AC | 判定と証拠 |
| --- | --- |
| AC1 | PASS — 実CLI/両TTY/served DOMの保存・読取、複数行、検索・分類、削除取消/確定。保存内容は通常CLIでも確認 |
| AC2 | PASS — server限定試験の会話種別分離、正式の同会話別paneと再起動後の再報告・保存読取 |
| AC3 | PASS — serverのCAS/失効/A→B→A/actual rename境界、Webのsource/connection交代と旧一覧抑止・元draft保持 |
| AC4 | PASS — server受理済み変更の切断/置換後不明、served DOMの保存/未編集削除の結果不明控え、新接続の明示照合、readonly baseline採用、自動再送なし |
| AC5 | PASS — reader8件の3形式/Claude標準tasks、正式ToDoの最新/空/partialとCopilot unsupported、開いた画面の更新 |
| AC6 | PASS — readerの子記録排除/原記録非変更、server source失効と公開検査、served DOM旧一覧抑止、正式PTY入力非漏洩 |
| AC7 | PASS — 実CLIの自pane/認証UUID/prefix、required入力2と認証拒否3、私有CAの実WSS、serverのcap/run/操作制限 |
| AC8 | PASS — DTO/reader/serverの型・容量・破損・リンク/差替え・partial/unavailable、保存失敗時の既存文書保持 |
| AC-I1 | PASS — served modal/両TTYの通常入口・閉鎖・dirty破棄取消/確定 |
| AC-I2 | PASS — Web/TUIの新規・保存・削除確認/取消、dirty維持と読込/明示baseline採用 |
| AC-I3 | PASS — TTYの検索/選択/複数行/保存/削除/ToDo/復帰のキー、Webの検索・group/tag絞込と保存/Escape |
| AC-I4 | PASS — served DOMの見出し/呼出元フォーカス、TTYのACK後private actor往復、交代時の入力抑止 |
| AC-I5 | PASS — 窓操作前後のprivate PTY入力比較、閉鎖後のactual入力復帰、browser送信frame比較とprivate actor受信 |

### 起動確認の生出力

```
smoke: 20261204-native-session-tools
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --session-tools
ok private CLI: authenticated UUID/prefix, own-pane notes and todos, rejection and record unchanged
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

Running 1 test using 1 worker

[1/1] tests/session-tools-ui.spec.ts:24:1 › served modal notes CRUD, draft guards, focus and live ToDo snapshots
  1 passed (27.3s)
smoke: pass (exit 0)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

## 最終レビュー後の追加修正

正式v7の受入操作は成功したが、fresh最終R1でTUIのserver outcome_unknownとpending中接続失効の分類不足を発見。AC4を再び未受入とし、対象修正と限定検証・正式候補更新・差分再レビューを行う。

### 最終R1修正前の回帰失敗

既存の拒否・失効・明示採用を挙動等価な小関数へ抽出し、同じproduction関数を呼ぶ4件を追加。修正前sourceのSHA/modeと全体を私有 `outcome-red.{json,rs}` に保存。`cargo test --release --locked -p sodashitsu-tui --lib session_tools`（session-tools-tui-outcome-red）exit101、37.094秒。6PASS/3FAIL。新規4件のうち未送信以外の確定拒否/Read区別1件PASS、server不明・pending失効・再読取前の採用3件FAILを修正前に確認した。

```
running 9 tests
test view::tab::session_tools::tests::closing_during_read_preserves_retained_draft_and_mutations_wait ... ok
test view::tab::session_tools::tests::draft_cannot_be_reused_after_retirement_or_unknown ... ok
test view::tab::session_tools::tests::multiline_editor_keeps_draft_status_and_confirmation_visible ... ok
test view::tab::session_tools::tests::search_matches_body_and_tags_and_sorts_by_group_time_and_id ... ok
test view::tab::session_tools::tests::read_and_definite_rejection_do_not_mark_unknown ... ok
test view::tab::session_tools::tests::watch_response_requires_matching_subscription_and_exact_source ... ok
test view::tab::session_tools::tests::server_unknown_mutation_retains_draft_until_explicit_adoption ... FAILED
test view::tab::session_tools::tests::invalidation_of_pending_mutation_retains_unknown_draft ... FAILED
test view::tab::session_tools::tests::unknown_requires_fresh_read_before_explicit_adoption ... FAILED

failures:

---- view::tab::session_tools::tests::server_unknown_mutation_retains_draft_until_explicit_adoption stdout ----

thread 'view::tab::session_tools::tests::server_unknown_mutation_retains_draft_until_explicit_adoption' (3872900) panicked at crates/tui/src/view/tab/session_tools.rs:701:9:
assertion failed: draft.unknown

---- view::tab::session_tools::tests::invalidation_of_pending_mutation_retains_unknown_draft stdout ----

thread 'view::tab::session_tools::tests::invalidation_of_pending_mutation_retains_unknown_draft' (3872896) panicked at crates/tui/src/view/tab/session_tools.rs:701:9:
assertion failed: draft.unknown
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- view::tab::session_tools::tests::unknown_requires_fresh_read_before_explicit_adoption stdout ----

thread 'view::tab::session_tools::tests::unknown_requires_fresh_read_before_explicit_adoption' (3872901) panicked at crates/tui/src/view/tab/session_tools.rs:698:9:
assertion `left == right` failed
  left: NoteFields { title: "", body: "", tags: [], group: "" }
 right: NoteFields { title: " editoriginal", body: "body", tags: ["tag"], group: "group" }


failures:
    view::tab::session_tools::tests::invalidation_of_pending_mutation_retains_unknown_draft
    view::tab::session_tools::tests::server_unknown_mutation_retains_draft_until_explicit_adoption
    view::tab::session_tools::tests::unknown_requires_fresh_read_before_explicit_adoption

test result: FAILED. 6 passed; 3 failed; 0 ignored; 0 measured; 417 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

- 最終R1修正後: session-tools-tui-outcome-green exit0、38.555秒、同じTUI範囲9件PASS。server不明/pending失効/Readでは採用しない/fresh読取前の採用禁止、未編集DELETE、確定拒否とUnsentの区別を確認。cargo fmt -- --check exit0。新規4件を重複なく加えてRust66 unique、Web3、正式2の計71。ただし更新したSodaの正式確認はこの後に行う。赤を先に実行して証拠を保持したため、同じ欠陥を戻す追加変異試験は繰り返さない。

## 最終R1修正後の正式起動 v8

HEAD `f4f0f8d1` と同じ外部worktree、tracked product差分なし。candidate-v3（manifest source同HEAD、更新したSoda/不変CLI・Web資源）を固定。shipping-v3 exit0、124.600秒。正式v8 exit0、37.85秒。Python groupとserved browser1件PASS、skip0。現在候補のRust66 unique＋Web3＋正式2の計71、AC4を含む全13AC PASS。旧候補のv7から修正したTUI保存成否分類は赤→green9件でも確認し、正式では両通常TTYと全通常クライアント経路を再確認した。config bytes/modeと固定組は実行前後不変。

```
smoke: 20261204-native-session-tools
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --session-tools
ok private CLI: authenticated UUID/prefix, own-pane notes and todos, rejection and record unchanged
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

Running 1 test using 1 worker

[1/1] tests/session-tools-ui.spec.ts:24:1 › served modal notes CRUD, draft guards, focus and live ToDo snapshots
  1 passed (27.5s)
smoke: pass (exit 0)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

## 最終判定

全13AC受入、現在候補71確認（Rust66/Web3/正式2 group）、skip0。fresh独立最終R1 must1は修正済み、差分再レビューR2追加0。進捗の固定重み・基準・受入段階は変えず、親台帳・progress JSON/Markdownへ証拠を同期。前回JSONとの比較で82.58690314660464%は不変、完全45/67、段階141/225。追加起動providerは別の残る利用操作として継続する。strict verifyはOK。
