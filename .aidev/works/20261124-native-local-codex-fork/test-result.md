# テスト結果 · LinuxでCodexの会話を同じ場所へ分岐する

## サーバーと事前確認

- 実PTYで認証済みの子フック、同一runの作業場所の変更、以前の確認IDと確認なしの開始の拒否、Codexのworktreeを直接要求したときの子とGitの変更0件を確認した。
- 空白と単一引用符のある固定実行ファイルと作業パスを使った。引用後のLinuxの1行に収まらないパスは子の作成前に拒否し、通常のパスはシェルから `fork UUID --cd DIR` の順に一度届いた。子はCodexの許可待ち、準備完了、通常入力を順に観測した。全量を受理した子だけの分岐注記を確認した。
- Rustの分岐関係22件とVueクライアント149件が通過した。先行する配布候補でClaude Codeの同じ場所、従来のworktree、最初の知らせを実端末で確認した。

## 失敗の証跡

Codexのフックを受け付けても物理元をClaude Codeにしか記録しない候補では、次の応答になった。現行の認証フックでCodexの物理元を結線した後、同じfixtureが通った。

```text
AssertionError: {'id': 13, 'result': {'reason': 'reported_agent_changed', 'status': 'unavailable'}}
ok Codex fork: physical cwd revisions, strict checkout rejection, quoted argv, readiness and real child input
```

Codexに対応しない、別の固定配布版でも同じ報告を受けて `wrong_engine` を返すことを確認した。

CLIから取得した確認IDを開始要求に渡す処理だけを外すと、同じ接続に送った開始要求の確認IDが欠け、回帰テストが失敗した。修正版のファイルを復元し、`cmp` で一致を確認した。

```text
---- agent_fork::flow::notice_tests::same_directory_start_uses_the_confirmed_preview_for_both_engines stdout ----

thread 'agent_fork::flow::notice_tests::same_directory_start_uses_the_confirmed_preview_for_both_engines' (774078) panicked at crates/sodactl/src/agent_fork/flow.rs:404:17:
assertion `left == right` failed
  left: Object {"id": Number(2), "method": String("agent_fork_start"), "params": Object {"pane_id": String("00000000-0000-0000-0000-000000000002"), "run_id": String("00000000-0000-0000-0000-000000000003"), "workspace_id": String("00000000-0000-0000-0000-000000000001")}}
 right: Object {"id": Number(2), "method": String("agent_fork_start"), "params": Object {"pane_id": String("00000000-0000-0000-0000-000000000002"), "preview_id": String("00000000-0000-0000-0000-000000000006"), "run_id": String("00000000-0000-0000-0000-000000000003"), "workspace_id": String("00000000-0000-0000-0000-000000000001")}}
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'agent_fork::flow::notice_tests::same_directory_start_uses_the_confirmed_preview_for_both_engines' (774078) panicked at crates/sodactl/src/agent_fork/flow.rs:421:57:
called `Result::unwrap()` on an `Err` value: Failure { name: "ForkOutcomeUnknown", code: 1, .. }


failures:
    agent_fork::flow::notice_tests::same_directory_start_uses_the_confirmed_preview_for_both_engines

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 79 filtered out; finished in 0.01s
```

## CLI・Vue・端末版の結線

- 配布入口のコードをTerra mediumで結線した。CLI対象1件、端末版の分岐5件、Vueクライアント149件、Vue型検査とRust書式検査が通過した。Vue全体664件は確認応答の検査を追加する前に通過し、追加後に対象のクライアントを再実行した。

## 配布スモークの失敗記録

Claude CodeのCLI回帰試験で、同じ場所の確認を追加した後に、準備待ちの観測と確認が重なり、CLIが起動前に終了した。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_fork.py", line 1154, in <module>
    observation = exercise(root, Path(sys.argv[2]).resolve(strict=True),
                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_fork.py", line 1136, in exercise
    verify_cli(stack, cli, url, token, cookie, observer, workspace, pane)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_fork.py", line 201, in verify_cli
    child = wait_for_cli_child(observer, previous, process, expected)
            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_fork.py", line 180, in wait_for_cli_child
    raise AssertionError(f"fork CLI exited before creating a terminal: {stderr.strip()}")
AssertionError: fork CLI exited before creating a terminal: {"error":{"message":"the terminal or fork service is busy","name":"ForkBusy"}}
```

確認を再照会する処理だけを外した負の対照でも、同じ `ForkBusy` が再現した。

```text
---- agent_fork::flow::notice_tests::same_directory_retries_only_the_read_only_capacity_reply stdout ----

thread 'agent_fork::flow::notice_tests::same_directory_retries_only_the_read_only_capacity_reply' (798839) panicked at crates/sodactl/src/agent_fork/flow.rs:415:53:
called `Result::unwrap()` on an `Err` value: Failure { name: "ForkBusy", code: 1, .. }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    agent_fork::flow::notice_tests::same_directory_retries_only_the_read_only_capacity_reply

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 80 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

## 配布版の結合検証

- Codexの管理WebSocket、CLI、Chromium、Linux端末の各入口で、実PTYの確認、対象の子への移動と通常入力を確認した。子に届いた起動引数と引用符入りの作業場所を照合した。
- ChromiumではCodexのworktree導線が表示されず、管理WebSocketからの直接要求でも子とGitの変更は0件だった。端末版では同じ場所の確認だけが表示され、Wを入力してもworktreeへ進まず、次の確認で同じ場所の子を開いた。W入力そのものを受理したことを示す独立したACKは取得できない。
- Claude Codeの既存の同じ場所、worktree、最初の知らせの回帰試験を実行した。CLIの確認が容量不足を受けた場合の回帰は修正し、対象のCLI外部スモークで再確認した。
- 不正な会話UUIDを `bad_session_id` で拒否した。子シェルの準備中に開始接続の資格を失効させると、コマンドを実行せず子を回収した。CLIの開始応答を切断すると `ForkOutcomeUnknown` を返し、開始要求は1回だった。
- 同じrun内の会話UUIDの交代と古い確認の拒否はCodexの実PTYで確認した。物理報告プロセスと子runの交代は、エンジン共通経路のPTY検証と既存の子run交代試験で確認した。

## 確定候補 `39fbb1fe` の判定

- 隔離したdetached worktreeから、配布用の `soda` と `sodactl` でaidev smoke 2本が通過した。通常管理WebSocketで無効UUID、物理CWDと確認ID、固定引数、準備・入力、資格失効、切断時の開始要求1回を確認した。配布CLI・外側TTYで、同じ場所の子への移動と通常入力を確認した。
- 配布Vueの実ChromiumはCodexの1件とClaude Codeの3件がそれぞれ通過した。CLIのClaude Code同じ場所の試験と、Linux端末版の同じ場所、worktree、最初の知らせの試験も通過した。
- 要件と設計・タスクの対応は `aidev coverage --strict` の4/4件が通過した。
- 同じ確定コミットの隔離worktreeから、Claude CodeのCLIのworktree分岐と最初の知らせの回帰スモークもそれぞれ通過した。
