# 検証 — 接続先の固定プロジェクトで実行する非対話コマンド

## 配布用ビルド R1

コミット `320eb4f` を隔離作業ツリーと専用HOMEで検証した。実行基盤13件、Git31件、Git HTTP6件、処理枠9件、計59件が通過した。実 `soda` の通常Gitとファイルのスモークが通過し、隔離ツリーに追跡差分はなく、元のスモーク設定52件をバイト単位で復元した。 [生ログ](external-machine-operator-project-exec-core-r1.log) [証跡](external-machine-operator-project-exec-core-r1.json)

## 失敗の証跡

R1の配布用スモークでは失敗が発生しなかった。R1とは別に、直接起動した子がプロセスグループを移った後の期限切れを対象とする回帰試験を追加した。


```text
$ CARGO_INCREMENTAL=0 /home/asaomaro/.cargo/bin/cargo test --offline --locked -p sodashitsu-server --lib deadline_reaps_direct_child_even_if_it_changed_process_groups
    Finished `test` profile [unoptimized + debuginfo] target(s) in 52.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/693ceeb5c4ef5d85/out/sodashitsu_server-693ceeb5c4ef5d85)

running 1 test
test runtime::project_exec::broker::tests::deadline_reaps_direct_child_even_if_it_changed_process_groups ... FAILED

failures:

---- runtime::project_exec::broker::tests::deadline_reaps_direct_child_even_if_it_changed_process_groups stdout ----

thread 'runtime::project_exec::broker::tests::deadline_reaps_direct_child_even_if_it_changed_process_groups' (1249638) panicked at crates/server/src/runtime/project_exec/broker/tests.rs:274:5:
assertion failed: !dir.0.join("survived").exists()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::project_exec::broker::tests::deadline_reaps_direct_child_even_if_it_changed_process_groups

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 823 filtered out; finished in 2.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

移動先を試験専用のグループにした後、修正前の配布用コミット `320eb4f` にその試験だけを加え、隔離ツリーで同じ失敗を確認した。試験ファイルをバイト単位で戻し追跡差分が空であることを検証した。 [生ログ](negative-direct-child-r2.log)

```text
$ /home/asaomaro/.cargo/bin/cargo test --offline --locked -p sodashitsu-server --lib deadline_reaps_direct_child_even_if_it_changed_process_groups
negative control: exact 320eb4f product with only the new isolated test file
   Compiling sodashitsu-protocol v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/protocol)
   Compiling sodashitsu-apps v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/apps)
   Compiling sodashitsu-workspace-files v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/workspace-files)
   Compiling sodashitsu-display v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/display)
   Compiling sodashitsu-artifacts v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/artifacts)
   Compiling sodashitsu-agent-observation v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/agent-observation)
   Compiling sodashitsu-machines v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/machines)
   Compiling sodashitsu-agent-usage v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/agent-usage)
   Compiling sodashitsu-extension-host v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/extension-host)
   Compiling sodashitsu-tasks v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/tasks)
   Compiling sodashitsu-work-inspection v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/work-inspection)
   Compiling sodashitsu-extension-package v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/extension-package)
   Compiling sodashitsu-server v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 56.50s
     Running unittests src/lib.rs (/workspaces/sodashiitsu-rust/target/debug/build/sodashitsu-server/693ceeb5c4ef5d85/out/sodashitsu_server-693ceeb5c4ef5d85)

running 1 test
test runtime::project_exec::broker::tests::deadline_reaps_direct_child_even_if_it_changed_process_groups ... FAILED

failures:

---- runtime::project_exec::broker::tests::deadline_reaps_direct_child_even_if_it_changed_process_groups stdout ----

thread 'runtime::project_exec::broker::tests::deadline_reaps_direct_child_even_if_it_changed_process_groups' (1255735) panicked at crates/server/src/runtime/project_exec/broker/tests.rs:289:5:
assertion failed: !dir.0.join("survived").exists()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::project_exec::broker::tests::deadline_reaps_direct_child_even_if_it_changed_process_groups

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 823 filtered out; finished in 2.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

最終ディレクトリ照合の後で明示停止を受理する試験では、修正前に実コマンドが起動した。 [生ログ](negative-prelaunch-r3.log)

```text
$ CARGO_INCREMENTAL=0 /home/asaomaro/.cargo/bin/cargo test --offline --locked -p sodashitsu-persist --features io --lib rejects_stop_after_directory_verification
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.14s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-persist/7d1fbfffcca9bad0/out/sodashitsu_persist-7d1fbfffcca9bad0)

running 1 test
test file::directory::tests::rejects_stop_after_directory_verification ... FAILED

failures:

---- file::directory::tests::rejects_stop_after_directory_verification stdout ----

thread 'file::directory::tests::rejects_stop_after_directory_verification' (1272374) panicked at crates/persist/src/file/directory/tests.rs:135:9:
assertion `left == right` failed
  left: None
 right: Some(Cancelled)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    file::directory::tests::rejects_stop_after_directory_verification

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 32 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-persist --lib`
```

## 起動確認

```text
native git history smoke passed: real Git, authentication, workspace switch, merge, bounds, parent environment isolation, normal restart and process reaping
native git commit diff smoke passed: real Git, first parent, root and empty commits, literal file, object type, dirty worktree isolation and process reaping
native git working tree smoke passed: actual status, staged and unstaged patches, untracked text, partial project, no Git writes and process reaping
native files process smoke passed: actual WS project setup, session, list/search/read/save/status, once-only receipt, conflict, project loss/ABA, normal restart, no replay and joined shutdown
smoke: pass (exit 0)
```

## 配布用ビルド R2

修正版コミット `fb084d3` を隔離作業ツリーと専用HOMEで検証した。実行基盤14件、Git31件、Git HTTP6件、処理枠9件、計60件が通過した。修正前に失敗した試験は、移動先の別プロセスが正常終了し、対象の直下の子が期限後のファイルを作らずに回収されることを確認した。実サーバーのGitとファイルスモークも通過した。追跡差分はなく、スモーク設定52件をバイト単位で復元した。 [生ログ](external-machine-operator-project-exec-core-r2.log) [証跡](external-machine-operator-project-exec-core-r2.json)

## 受け入れ基準ごとの判定

- AC1 合格。実シェルの入出力とEOF、入れ子の相対作業位置、設定済みPATH・HOME・UTF-8ロケールを確認した。親のダミー資格を子が継承せず、リンクと越境、ルート・子の差し替えを拒否した。
- AC2 合格。両出力が上限を超えても実子が完了し、各64 KiBと超過フラグを保持した。UTF-8置換、起動エラー、終了値、シグナル、取り込んだ両出力と停止理由を区別した。
- AC3 合格。現行実プロセスの明示停止、期限、所有の破棄、状態観測だけの中断を検証した。先に記録した理由を保存した。同じグループのパイプ保持者、別グループのパイプ保持者、別グループへ移った直下の子を検証した。
- AC4 合格。実シェル2件で3件目を拒否し、直接の子の回収後に再利用した。回収を確認できない注入試験では新規受付を停止した。配布用サーバーの実Git、HTTPと通常のファイル操作も確認した。

## 未検証の範囲

接続先Bの端末認可、受理・状態・停止の専用経路、AのCLIとMCPは後続。Linuxのローカル実行基盤に利用者向けの入口を追加する変更はないため、既存の起動確認を使った。

## 配布用ビルド R3

最終ディレクトリ照合後に停止を確認する修正 `585845b` を隔離作業ツリーと専用HOMEで検証した。実行基盤14件、Git31件、Git HTTP6件、処理枠10件、作業ディレクトリ9件、計70件が通過した。最後のディレクトリ照合後の明示停止と期限切れの両方で、実コマンドが起動せず枠が返ることを確認した。実サーバーのGitとファイルの起動確認も通過した。追跡差分はなく、元のスモーク設定52件をバイト単位で復元した。 [生ログ](external-machine-operator-project-exec-core-r3.log) [証跡](external-machine-operator-project-exec-core-r3.json)
