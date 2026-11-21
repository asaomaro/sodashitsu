# 検証 · 追加エンジンの前面検出

## T1 固定ルールと観測型

固定9ファイルと36規則を読み、実画面に基づく6種の入力、優先度、同点、未知、未定義のkindを受け入れない現行DTOを確認した。Vueの観測・通信・クライアントの65件と、型検査・配布アセットのビルドが通過した。Rustサーバーの `cargo check --offline --locked -p sodashitsu-server` が通過した。

R1の指摘に対応した回帰試験を修正前に実行した。規則本体または肯定の子に否定だけを置いた3件と、状態や根拠が矛盾するskip規則2件を受け入れて失敗した。

```text
$ cargo test --offline --locked -p sodashitsu-agent-observation a_profile_rejects_rules_without_positive_gates_and_conflicting_overlays
   Compiling sodashitsu-agent-observation v0.1.0 (/workspaces/sodashiitsu-rust/crates/agent-observation)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.52s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-agent-observation/ee6c4fd82c3c65af/out/sodashitsu_agent_observation-ee6c4fd82c3c65af)

running 1 test
test manifests::tests::a_profile_rejects_rules_without_positive_gates_and_conflicting_overlays ... FAILED

failures:

---- manifests::tests::a_profile_rejects_rules_without_positive_gates_and_conflicting_overlays stdout ----

thread 'manifests::tests::a_profile_rejects_rules_without_positive_gates_and_conflicting_overlays' (1727326) panicked at crates/agent-observation/src/manifests/tests.rs:245:5:
assertion `left == right` failed
  left: ["only not", "only not within all", "only not within any of not", "visible overlay", "overlay with state"]
 right: []
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    manifests::tests::a_profile_rejects_rules_without_positive_gates_and_conflicting_overlays

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 46 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-agent-observation --lib`
```

修正後は観測テスト47件が成功した。例外として、肯定条件から続くnotの直下にさらにnotを置く固定版の文法が成立することも確認した。

## T2 前面の実行名・ラッパー

観測47件、PTY 44件、PTY結合6件が成功した。実PTYで追加の直接名と別名、競合、外側と子の選択を検証した。隔離サーバーと実Nodeを使い、Bobのscript、同梱Cursorのscript、`exec -a` と任意のCAオプションを通常観測で取得した。無関係なNode scriptの後続引数、評価式、同梱外のNodeは未識別だった。

```text
actual Node wrapper case 0: bob
actual Node wrapper case 1: cursor
actual Node wrapper case 2: cursor
actual Node wrapper case 3: unrecognized
actual Node wrapper case 4: unrecognized
actual Node wrapper case 5: unrecognized
```

R1の絶対パスargv0のfixtureを修正前の識別に当てるとCursorを認識できなかった。

```text
$ cargo test --offline --locked -p sodashitsu-pty --features process --lib requires_the_cursor_bundle_executable_and_script_to_share_the_version_parent
   Compiling sodashitsu-pty v0.1.0 (/workspaces/sodashiitsu-rust/crates/pty)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.95s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-pty/7ed6b940c7f15140/out/sodashitsu_pty-7ed6b940c7f15140)

running 1 test
test linux::observation::wrapper::tests::requires_the_cursor_bundle_executable_and_script_to_share_the_version_parent ... FAILED

failures:

---- linux::observation::wrapper::tests::requires_the_cursor_bundle_executable_and_script_to_share_the_version_parent stdout ----

thread 'linux::observation::wrapper::tests::requires_the_cursor_bundle_executable_and_script_to_share_the_version_parent' (1744021) panicked at crates/pty/src/linux/observation/wrapper/tests.rs:45:9:
assertion `left == right` failed
  left: None
 right: Some(Cursor)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::observation::wrapper::tests::requires_the_cursor_bundle_executable_and_script_to_share_the_version_parent

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 43 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
```

修正後はラッパーの対象2件が成功した。裸の指定と絶対パスの指定を認め、相対パスを拒否する。実行ファイルとscriptの同じversionディレクトリーの照合を確認した。

## T3 実OSCと画面の観測

最終の `cargo test --offline --locked -p sodashitsu-terminal -p sodashitsu-agent-observation` は対象103件が成功した。Grokの正確な進捗入力、起動・明示解除と端末リセット、既存の数値進捗、題名の上限と優先度、同期更新と他エンジンの状態を実VTで確認した。

修正前は、OSC内でC0を落とした後に正常な進捗・題名と解釈して観測根拠を作った。実際の失敗を以下に記録する。

```text
$ cargo test --offline --locked -p sodashitsu-terminal --test native_metadata dropped_osc_controls
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.52s
     Running tests/native_metadata.rs (target/debug/build/sodashitsu-terminal/285c641bafaa63c4/out/native_metadata-285c641bafaa63c4)

running 1 test
test dropped_osc_controls_do_not_become_observation_hints_or_break_display ... FAILED

failures:

---- dropped_osc_controls_do_not_become_observation_hints_or_break_display stdout ----

thread 'dropped_osc_controls_do_not_become_observation_hints_or_break_display' (1753552) panicked at crates/terminal/tests/native_metadata.rs:110:5:
assertion `left == right` failed
  left: Some(Active)
 right: None
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    dropped_osc_controls_do_not_become_observation_hints_or_break_display

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-terminal --test native_metadata`
```

```text
$ cargo test --offline --locked -p sodashitsu-agent-observation --lib a_title_with_a_dropped_control
   Compiling sodashitsu-agent-observation v0.1.0 (/workspaces/sodashiitsu-rust/crates/agent-observation)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.18s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-agent-observation/ee6c4fd82c3c65af/out/sodashitsu_agent_observation-ee6c4fd82c3c65af)

running 1 test
test detect::tests::a_title_with_a_dropped_control_is_visible_but_is_not_grok_evidence ... FAILED

failures:

---- detect::tests::a_title_with_a_dropped_control_is_visible_but_is_not_grok_evidence stdout ----

thread 'detect::tests::a_title_with_a_dropped_control_is_visible_but_is_not_grok_evidence' (1753639) panicked at crates/agent-observation/src/detect/tests.rs:264:5:
assertion `left == right` failed
  left: ScreenBlocked
 right: None
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    detect::tests::a_title_with_a_dropped_control_is_visible_but_is_not_grok_evidence

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 48 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-agent-observation --lib`
```

## T4 配布入口の先行確認

開発ビルドで6種の隔離PTYを観測し、Museの旧runを拒否して新しい画面を描いたときだけ待機を示した。NodeでBobとCursorの正規ラッパーを起動し、固定版の絶対パスによる `exec -a` と通常の同梱実行を含めて観測した。独立したBのCopilotとGrokを実OpenSSHで選択し、旧scopeを拒否して新接続から現在の観測を読み取った。試験の画面は現在の端末高に合わせて下端に描画する。

```text
ok additional observation: six native PTYs, current screen states and new Muse run
ok additional observation: real Node wrappers and unrelated arguments
ok additional observation: real OpenSSH Copilot and Grok, retired scope refused
```

実Chromiumで配布アセットを読み、Cursorの種類、作業中の状態、根拠を既存の担当情報に表示した。端末が描画する入力を用い、担当情報には元の文字列が含まれないことを確認した。

## 配布候補 7b6d17a1 の検証

作業フォルダ外のクリーンなdetached worktreeで、releaseのRustテスト350件、Vitest 65件、Chromium 15件が成功した。PTY50件は2本で通過しており、合計は一度だけ数えた。サーバーの通常スイートで無視した5件は別の会話履歴・転送smokeが起動するための計測サーバーである。修正を含む配布版の起動確認8本が成功した。

## 受け入れ基準ごとの判定

- AC1 合格。6種類の実行名と別名を通常の実PTYで観測し、BobとCursorを実Nodeから起動した。同梱Node、絶対パスによる `exec -a`、CAオプションを照合し、評価式、無関係な引数、同梱外のNode、競合を分けた。
- AC2 合格。固定9ファイルの36規則を使い、肯定と否定、優先度、同点、作業中・承認待ち・待機・未知、実OSCを確認した。Grokの不正なOSCから観測根拠を作らず、表示用の数値と題名は所定の表示に届いた。Museの新runを前面で認識したときは未知、新しい画面を描いた後は待機だった。
- AC3 合格。配布版の通常観測で6種、実OpenSSHでCopilotとGrokを確認した。旧runと旧SSH scopeを拒否し、公開キー集合および生の表示と引数を含まないことを確認した。Chromiumでは既存の担当情報にCursorの種類・状態・根拠が表示された。Claude CodeとCodexは両SDKの実画面で初回指示、待機と手入力後の非待機を確認した。

## 起動確認

```text
smoke: 20261121-native-additional-agent-detection
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-extra-detection
ok additional observation: six native PTYs, current screen states and new Muse run
ok additional observation: real Node wrappers and unrelated arguments
ok additional observation: real OpenSSH Copilot and Grok, retired scope refused
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-observation-core
test result: ok. 49 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.77s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 44 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.95s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.37s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-observation-ui
      Tests  65 passed (65)
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
  15 passed (24.0s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-observation-runtime
test result: ok. 52 passed; 0 failed; 0 ignored; 0 measured; 951 filtered out; finished in 5.46s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 993 filtered out; finished in 0.52s
test result: ok. 129 passed; 0 failed; 5 ignored; 0 measured; 869 filtered out; finished in 5.97s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1002 filtered out; finished in 0.04s
native agent runtime smoke passed: actual cookie/owned PTY/VT, bounded private DTO, fixed errors, stop/restart and joined shutdown
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-operator-ready-screen
{"engine": "codex", "sdk": "rust", "actual_initial_model_input": true}
{"engine": "codex", "sdk": "node", "actual_initial_model_input": true}
{"engine": "codex", "sdk": "rust", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
{"engine": "codex", "sdk": "node", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
{"engine": "claude", "sdk": "node", "actual_initial_model_input": true}
{"engine": "claude", "sdk": "rust", "actual_initial_model_input": true}
{"engine": "claude", "sdk": "rust", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
{"engine": "claude", "sdk": "node", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-terminal -p sodashitsu-pty --features sodashitsu-pty/process
test result: ok. 44 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.97s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.37s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.63s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 8 本)
```

## 未検証の穴

追加6種の画面は固定版の記録を実PTYで再生した。BobとCursorのラッパー検証は実Nodeを使った。他の追加エンジンのインストール済み製品を起動してモデルへ接続する試験は、この観測作業では行っていない。会話本文と利用状況は親計画T8.08の後続作業に属する。

## 最終独立レビュー R1の指摘を再現

配布候補 `7b6d17a1` の実サーバーと隔離PTYを使い、Grokの正常OSCをカーソル1行目で送った。40行以上の通常画面で旧実装はunknownを返し、修正前の試験が失敗した。独立確認では同じ進捗のままカーソルを最下行に移すとworking、観測範囲に折り返し行を追加すると再びunknownだった。

```text
$ python3 -u scripts/smoke_agent_extra_detection.py /tmp/soda-native-live-external-omw5fkrr/worktree/target/release/soda
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_extra_detection.py", line 228, in <module>
    local(pair)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_extra_detection.py", line 147, in local
    assert wait_for(pair.url, pair.cookie, target, kind, state) == identity
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_extra_detection.py", line 103, in wait_for
    assert time.monotonic() < deadline, (kind, expected, status, value)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: ('grok', 'working', 200, {'version': 1, 'workspace_id': '73ffb53c-8859-46d4-800b-1d2558c07436', 'pane_id': '13b4b41e-76dc-461c-92ea-742496cdf15b', 'run_id': 'dbed01b5-f7c3-47a5-a40b-04be18f3045a', 'observed_at': 1795238928699, 'expires_at': 1795238933699, 'status': 'observed', 'agent': {'id': '9f517ddc-7fee-4ef3-9eed-a0581de5600c', 'kind': 'grok', 'state': 'unknown', 'evidence': 'none'}})
```

修正後は観測クレートの50件が通過した。修正後のサーバーで、Grokのカーソルを上部に置いたときと、折り返し行が実際に配信されたあとに、同じ観測IDでworkingを取得した。他の5種、Nodeラッパー、隔離OpenSSHの旧接続排除も同時に通過した。

```text
test result: ok. 50 passed; 0 failed; 0 ignored
ok additional observation: six native PTYs, current screen states and new Muse run
ok additional observation: real Node wrappers and unrelated arguments
ok additional observation: real OpenSSH Copilot and Grok, retired scope refused
```

配布候補 `dca0b599` の初回試行では、ローカル6種・Node・遠隔の新旧スコープ検証後、隔離SSHの終了確認で一度失敗した。同じリリースバイナリと同じ試験を2回単独実行すると、いずれもリレーのエラーは0件、開始2件と正常終了2件が一致した。全コマンドを同じコミットで再実行する。

```text
ok additional observation: real OpenSSH Copilot and Grok, retired scope refused
File "scripts/smoke_agent_import.py", line 274, in stop_servers
    assert not pair.peer.errors
AssertionError
smoke: fail (exit 1, 7 本)

standalone same release
0 [] 2 2
1 [] 2 2
```

## 差し戻し後の外部worktreeでの検証

`dca0b599` のリリースビルドで、Grokの上部カーソルと折り返しを含む追加観測、実OpenSSH、既存の観測・入力を再検証した。Rustの対象297件、Vitest 65件、実Chromium 15件が通過した。テスト5件は別経路の隔離サーバー起動用で、通常試験ではignored。実Claude CodeとCodexでは、隔離した入力でRustとNodeの両SDKによる空欄時の待機を確認し、入力済みの下書きでは待機の確定が抑止された。

```text
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-extra-detection
ok additional observation: six native PTYs, current screen states and new Muse run
ok additional observation: real Node wrappers and unrelated arguments
ok additional observation: real OpenSSH Copilot and Grok, retired scope refused
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-observation-core
test result: ok. 50 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.81s
test result: ok. 44 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.02s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.37s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-observation-ui
      Tests  65 passed (65)
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
  15 passed (25.3s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-observation-runtime
test result: ok. 52 passed; 0 failed; 0 ignored; 0 measured; 951 filtered out; finished in 5.47s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 993 filtered out; finished in 0.53s
test result: ok. 129 passed; 0 failed; 5 ignored; 0 measured; 869 filtered out; finished in 5.93s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1002 filtered out; finished in 0.04s
native agent runtime smoke passed: actual cookie/owned PTY/VT, bounded private DTO, fixed errors, stop/restart and joined shutdown
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-operator-ready-screen
{"engine": "codex", "sdk": "rust", "actual_initial_model_input": true}
{"engine": "codex", "sdk": "node", "actual_initial_model_input": true}
{"engine": "codex", "sdk": "rust", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
{"engine": "codex", "sdk": "node", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
{"engine": "claude", "sdk": "rust", "actual_initial_model_input": true}
{"engine": "claude", "sdk": "node", "actual_initial_model_input": true}
{"engine": "claude", "sdk": "rust", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
{"engine": "claude", "sdk": "node", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 7 本)
```
