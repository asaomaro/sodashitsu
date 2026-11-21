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
