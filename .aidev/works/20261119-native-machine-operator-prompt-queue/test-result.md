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

## 配布用ビルドの受け入れ

コミット `ba28752c01e597807cd6b4260158a3ba80f38d41` の独立worktreeとtarget、隔離HOMEで実行した。タスク型56件、通常ファイル42件、サーバーのタスク59件と起動7件、Rust SDK11件の計175件、Node SDK14件、および実OpenSSHシナリオ1件が成功。元の設定52入口をバイト単位で復元し、独立worktreeの追跡対象に変更はなかった。

|受け入れ基準|結果|
|---|---|
|AC1|元の拡張実行と現在のアプリ、起動成功、Bの現在のActorとPJを確認した。起動待ち、引受だけ、起動失敗、不明、同じ拡張の別アプリ、切断後、期限切れを拒否した。|
|AC2|空、無効UTF-8、64 KiB超過、外部へのシンボリックリンクを拒否した。置換を観測して元のPJに戻した場合も旧依頼は失効。同時の同名は一件、別名は一件だけ受理し、元の本文を保持した。|
|AC3|現行のSDKによる受付と同じIDの照会を確認した。拡張の応答に本文・引受値・Aの実行先は無い。切断および期限切れでは本文を保持しない。|
|AC4|実OpenSSHと実Rust/Nodeプロセスで別の実アプリを拒否し、同名の元ファイルを削除して再要求・照会しても同じ受付を確認。稼働中のAのPTYへの追加入力は0バイト。|

[配布用ログ](external-machine-operator-prompt.log)と[集計](external-machine-operator-prompt.json)を保存した。

## 独立最終レビューの回帰試験

既に開いていた物理ルートの安定ハンドル取得に置換を挟むと、旧実装は物理失効を一般の変更に変換した。次の試験は、失効の観測を、安定ハンドル・子ディレクトリ・直下ファイルの照合で保持し、存在しない子の結果と区別する。

```text
running 1 test
test fs::tests::scoped_read_distinguishes_an_already_pinned_root_replacement_from_a_missing_file ... FAILED

failures:

---- fs::tests::scoped_read_distinguishes_an_already_pinned_root_replacement_from_a_missing_file stdout ----

thread 'tokio-rt-worker' (767421) panicked at crates/workspace-files/src/fs/tests.rs:416:9:
assertion `left == right` failed
  left: Changed
 right: Stale
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'fs::tests::scoped_read_distinguishes_an_already_pinned_root_replacement_from_a_missing_file' (767420) panicked at crates/workspace-files/src/fs/tests.rs:432:6:
called `Result::unwrap()` on an `Err` value: Internal


failures:
    fs::tests::scoped_read_distinguishes_an_already_pinned_root_replacement_from_a_missing_file

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 24 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-workspace-files --lib`
```

先行呼出が空のファイルを読んだ後で一時停止し、同名の並行要求が有効な本文で先に通った。旧実装は先に確定した同じIDを返さず、先行呼出の読取りエラーを返した。修正後は同名で同じID、別名で競合を返す。

```text
running 1 test
test runtime::tasks::hub_tests::operator_prompt_serializes_overlapping_submissions_and_retires_a_changed_project ... FAILED

failures:

---- runtime::tasks::hub_tests::operator_prompt_serializes_overlapping_submissions_and_retires_a_changed_project stdout ----

thread 'runtime::tasks::hub_tests::operator_prompt_serializes_overlapping_submissions_and_retires_a_changed_project' (767033) panicked at crates/server/src/runtime/tasks/hub_tests.rs:1627:34:
called `Result::unwrap()` on an `Err` value: BusinessError { code_bytes: 17, message_bytes: 42, .. }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::tasks::hub_tests::operator_prompt_serializes_overlapping_submissions_and_retires_a_changed_project

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 768 filtered out; finished in 6.07s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後の開発ビルドで、物理ルートを復元した後の観測と、同名・別名の並行呼出を含むサーバー対象4件、通常ファイルと永続化の111件が成功した。ファイルエラーの場合も、現行PJが確認済みであることを前提に確定済みの受付を先に返す。

## R2の配布用再検証

製品 `0f8bb8b941838fc19ad06dff4e8417251503f14b` の対象Rust189件、Node SDK14件、実OpenSSHシナリオ1件が成功した。永続化と通常ファイルの変更を含む試験で、安定ハンドル、子のオープン、直下ファイルの最終照合が観測した物理ルート置換を保持した。先行する本文の読取り失敗と同名・別名の並行確定も実サーバー試験で確認した。

両SDKは実OpenSSHで、実アプリに対応する一件を登録し、同名再要求と照会で同じIDを返した。別の実アプリを指定した操作を拒否し、Aの端末への追加入力は0バイト。設定の52入口をバイト単位で復元し、外部worktreeの追跡対象に変更はなかった。

[再検証ログ](external-machine-operator-prompt-r2.log)と[集計](external-machine-operator-prompt-r2.json)を保存した。
