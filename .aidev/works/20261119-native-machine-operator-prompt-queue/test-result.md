# 検証記録 — 接続先の追加指示の受付

## T1

現行の追加指示の登録・照会を、厳密な入力と受付の相関で確認した。Rustのタスク型とSDKの計107件、Node SDK14件、TypeScriptの型検査が通過した。

## T2

サーバーのタスク関連58件が通過した。実行中拡張の現行権限を使い、同じ拡張の別の実アプリ、起動待ち、引受済みだけ、起動失敗、不明、期限切れ、Actorの切断を拒否した。実ファイルの空、無効なUTF-8、64 KiB超過、外部へのシンボリックリンクを拒否した。同名と別名の二つの登録をそれぞれ実際に重ね、受付IDが一件のみで本文が変わらないことを観測した。物理PJを読み取り中に置換し、元の名前への戻し後も旧依頼が復活しなかった。

初回のテストはシンボリックリンクの拒否を `task_file_invalid` と期待したが、既存の固定FD読取りが返すIO失敗は `task_unavailable` だった。理由の期待値を訂正し、本文と受付が作られないことを含めて再実行した。

### T2の物理PJ置換の負対照

最初の照合直後に物理PJを置換し、読取りの後、最終照合前に戻した。旧実装は読取りが観測した物理失効を捨てて `task_file_invalid` としていた。物理ルートとUTF-8文書を別に照合して、既知の物理失効をその場で台帳に残した。修正後の追加指示4件と、ファイル層42件が成功した。

```text
running 1 test
test runtime::tasks::hub_tests::operator_prompt_keeps_a_project_invalidation_observed_inside_the_read ... FAILED

failures:

---- runtime::tasks::hub_tests::operator_prompt_keeps_a_project_invalidation_observed_inside_the_read stdout ----

thread 'runtime::tasks::hub_tests::operator_prompt_keeps_a_project_invalidation_observed_inside_the_read' (728264) panicked at crates/server/src/runtime/tasks/hub_tests.rs:1749:5:
assertion `left == right` failed
  left: "task_file_invalid"
 right: "task_not_found"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::tasks::hub_tests::operator_prompt_keeps_a_project_invalidation_observed_inside_the_read

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 768 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T3

開発用の実OpenSSHとA/Bで、RustとNodeの実SDKそれぞれが現在のアプリから追加指示の受付と照会を実行した。元ファイルを削除しても同じIDを返し、同じ拡張の別アプリは拒否した。Aの実PTYの追加入力は0バイトであり、追加の専用チャネルは開かなかった。Bの修正後を隔離配布用で再実行する。
