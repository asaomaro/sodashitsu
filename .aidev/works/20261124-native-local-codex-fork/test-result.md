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
