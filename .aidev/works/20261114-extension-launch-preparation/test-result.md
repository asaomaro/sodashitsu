# テスト結果: 拡張の起動準備

## 失敗の証跡
clippy初回はcollapsible_if 3件で失敗。動作修正ではなくRust書式の修正。

```text
$ /home/asaomaro/.cargo/bin/cargo fmt --all --check
$ /home/asaomaro/.cargo/bin/cargo clippy --workspace --all-features --all-targets --locked -- -D warnings
    Checking sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
error: this `if` statement can be collapsed
   --> crates/extension-host/src/launch.rs:108:5
    |
108 | /     if context.scope == Scope::Project {
109 | |         if let Some(path) = env.get_mut(std::ffi::OsStr::new("PATH")) {
110 | |             *path = project_path(path);
111 | |         }
112 | |     }
    | |_____^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#collapsible_if
    = note: `-D clippy::collapsible-if` implied by `-D warnings`
    = help: to override `-D warnings` add `#[allow(clippy::collapsible_if)]`
help: collapse nested if block
    |
108 ~     if context.scope == Scope::Project
109 ~         && let Some(path) = env.get_mut(std::ffi::OsStr::new("PATH")) {
110 |             *path = project_path(path);
111 ~         }
    |

error: this `if` statement can be collapsed
   --> crates/extension-host/src/launch.rs:119:5
    |
119 | /     if context.scope == Scope::Project {
120 | |         if let Some(root) = &context.root {
121 | |             env.insert("SODA_PROJECT_ROOT".into(), root.as_os_str().to_owned());
122 | |         }
123 | |     }
    | |_____^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#collapsible_if
help: collapse nested if block
    |
119 ~     if context.scope == Scope::Project
120 ~         && let Some(root) = &context.root {
121 |             env.insert("SODA_PROJECT_ROOT".into(), root.as_os_str().to_owned());
122 ~         }
    |

error: this `if` statement can be collapsed
   --> crates/extension-host/src/launch.rs:124:5
    |
124 | /     if let Some(url) = &context.server_url {
125 | |         if !url.is_empty() {
126 | |             env.insert("SODA_SERVER_URL".into(), url.clone());
127 | |         }
128 | |     }
    | |_____^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#collapsible_if
help: collapse nested if block
    |
124 ~     if let Some(url) = &context.server_url
125 ~         && !url.is_empty() {
126 |             env.insert("SODA_SERVER_URL".into(), url.clone());
127 ~         }
    |

error: could not compile `sodashitsu-extension-host` (lib) due to 3 previous errors
warning: build failed, waiting for other jobs to finish...
error: could not compile `sodashitsu-extension-host` (lib test) due to 3 previous errors
```

## 実行したもの
- cargo fmt --all --check: pass。
- cargo clippy --workspace --all-features --all-targets --locked -- -D warnings: 書式修正後pass。
- cargo test --workspace --all-features --locked: 37 passed / 0 failed / 0 ignored。旧frame/line/processを含む。raw出力はchecks-output.txt。
- cargo build --release --locked: pass（既定feature）。
- cargo build --release --locked -p sodashitsu-extension-host --features test-support --bin soda-extension-fixture --examples: pass。
- coding中の実launch smoke: native/Node/legacyのenv/argv/NDJSON/EOF pass。

## 受け入れ基準ごとの判定
- AC1: pass — 原本hash付き旧builderの72合成ケースと一致（環境テスト1件の内部で全件照合）。
- AC2: pass — 全ケースbase不変、旧URL排除/明示URLのみ復活、raw OS値とPATHの保持を確認。製品APIは固定エラーのみで環境をログしない。
- AC3: pass — filesystemテスト5件で設定優先/invalid/no fallback/PATH順/permissions/missing/相対・空PATH/project安全化/自己symlinkとhardlink/非UTF8パスを確認。候補scriptが実行されたら残すmarkerも不在。
- AC4: pass — adapter単体1件に加え、実native/Node/legacy子のsmokeで合成env、複雑なargv、NDJSON、終了を確認。
- AC5: test範囲pass — fmt/clippy/tests/build。独立最終reviewはreview工程で記録する。外部smoke出力は下節。

## 未検証の穴（skip / 環境不足）
- 自動テストignore/skipは0。Windows/macOSの実装/実機、Linux muslは対象外で未検証。
- Node候補の真正性/version/package互換はfilesystem探索で保証しない。実Node fixtureはこの実行環境のみ。
- 環境builderは一般API_KEY等の利用者変数を保持する。承認/scope controller、Node導入、JSON routing/rate/coalesce/restartは未実装。
- PATHの絶対ディレクトリの信頼、ファイルの検査後置換、意図的なgroup脱出はsandboxで防いでいない。
- server/TUI/desktop、正式な性能目標/起動停止比較、実環境切替/計画停止は未実施。既存稼働系と参照repoに変更なし。
- 人間の最終レビューは未実施。remote無しのため着地はlocal feature branchへのcommit。

## 既定featureの追加確認
- launch_nodeを既定featureで実行: 5 passed / 0 failed。OsStr importをprocess限定テスト内へ移動し、既定featureでも未使用importなし。変更はテストのimport位置のみで製品挙動は不変。
- cargo tree -p sodashitsu-extension-host --edges normal: crate本体のみ。準備moduleに通常依存追加なし。
- import移動直後のfmt --checkは次の差分を検出。cargo fmt適用後のfmt/clippyはpass。

```text
Diff in /workspaces/sodashiitsu-rust/crates/extension-host/tests/launch_node.rs:158:
 #[cfg(feature = "process")]
 #[test]
 fn adapters_preserve_argv_and_legacy_command() {
-    use std::ffi::OsStr;
     use sodashitsu_extension_host::launch::{
         Context, prepare_javascript, prepare_legacy, prepare_native,
     };
Diff in /workspaces/sodashiitsu-rust/crates/extension-host/tests/launch_node.rs:165:
+    use std::ffi::OsStr;
     let t = Temp::new();
     let node = t.executable("bin/node");
     let env = t.env(&[node.parent().unwrap()]);
```

## 初回起動確認（smoke）
staged patchを外部detached worktreeへ適用し、主作業CLIでmetricsを記録した。configの各smokeへ一時的に隔離先cdを付け、完了後byte一致で復元。snapshot/hash/exitはsmoke-environment.json。この初回smokeの後、テストimport移動とoverride回帰チェックを追加した。最終snapshotでのsmoke結果は後節に記録する。

```text
smoke: 20261114-extension-launch-preparation
$ cd /tmp/soda-launch-smoke-worktree-i5fdeyse/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-launch-smoke-worktree-i5fdeyse/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-launch-smoke-worktree-i5fdeyse/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-launch-smoke-worktree-i5fdeyse/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
smoke: pass (exit 0, 4 本)
```

## 最終reviewからの修正 / negative control
SODA_TEST_NODEのbasenameがnode以外でも指定ファイルを使うよう、隔離cwdのbin/nodeから指定runtimeへのsymlinkを用意した。check_launch_override.pyはcustom-runtimeというshell wrapperと実行markerで指定runtimeを使用した事実を検証し、--launchへ組み込んだ。
修正helperだけ旧版へ戻す→回帰チェック失敗→固定helperへbyte一致で復元→成功を確認した。機能コードは変更していない。

```text
$ python3 scripts/check_launch_override.py target/release/examples/launch_smoke target/release/soda-extension-fixture fixtures/process/environment.mjs

thread 'main' (761824) panicked at crates/extension-host/examples/launch_smoke.rs:62:80:
called `Result::unwrap()` on an `Err` value: NodeNotFound
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
launch smoke failed
explicit custom runtime executed: False
```

```text
$ python3 scripts/check_launch_override.py target/release/examples/launch_smoke target/release/soda-extension-fixture fixtures/process/environment.mjs
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
restored helper SHA256 45e951476d68ee6a8a4b6d290d1ba1b2e76145cc504108bab9bb1d85c82ebc12
```

## 最終起動確認（修正後snapshot）
Rust製品コードは初回テストから不変のため全体テストは重複実行せず、変更したsmoke配線と追加回帰チェックを外部worktreeで再実行した。4本全てpass。configもbyte一致で復元した。

```text
smoke: 20261114-extension-launch-preparation
$ cd /tmp/soda-launch-smoke-final-c3m6zucs/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-launch-smoke-final-c3m6zucs/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-launch-smoke-final-c3m6zucs/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-launch-smoke-final-c3m6zucs/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
smoke: pass (exit 0, 4 本)
```

## 最終判定
AC1–AC5 pass（このworkの限定範囲）。独立reviewはshould1件を修正・再点検して未解決0。人間reviewは未実施。
