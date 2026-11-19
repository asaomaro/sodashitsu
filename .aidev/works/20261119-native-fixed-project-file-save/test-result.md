# テスト結果 — 固定した作業先のファイル保存

## T1 固定して読んだ版の保存

ファイル操作の単体38件、値16件、コンパイル失敗の確認3件、既存の通常ファイルサービス39件が通過した。元のプロジェクト内にUTF-8とCRLFを保存して版を読み戻した。プロジェクトや子の差し替えでは元ファイルと置換ファイルを変更せず、一時ファイルを回収した。普通の読み取り票を固定保存へ渡そうとするとコンパイルで拒否される。

statが正しく、安定ハンドルが異なる場合に保存を拒否した。安定ハンドル照合を外した負対照では、対象を保存してしまい失敗した。

```text
   Compiling sodashitsu-workspace-files v0.1.0 (/workspaces/sodashiitsu-rust/crates/workspace-files)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.91s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-workspace-files/bdf90b29f1600a7a/out/sodashitsu_workspace_files-bdf90b29f1600a7a)

running 1 test
test fs::write::tests::scoped_save_rechecks_the_handle_even_with_the_same_project_stat ... FAILED

failures:

---- fs::write::tests::scoped_save_rechecks_the_handle_even_with_the_same_project_stat stdout ----

thread 'fs::write::tests::scoped_save_rechecks_the_handle_even_with_the_same_project_stat' (2583667) panicked at crates/workspace-files/src/fs/write/tests.rs:91:5:
assertion `left == right` failed
  left: Ok(Version { bytes: 64 })
 right: Err(Stale)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    fs::write::tests::scoped_save_rechecks_the_handle_even_with_the_same_project_stat

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 37 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-workspace-files --lib`
```

## T2 保存の効果と後処理

実ファイルでコミット前の期限切れと、コミット処理を所有した後の待機期限を分けて検証した。期限切れの前者は保存せず、後者は待機側の終了後も一度だけ置換して新しい版を返し、枠を解放した。現行の許可が拒否された場合は元ファイルを変更しない。一時領域の後処理に失敗した場合は、監視から実際の置換を判別できた。単体41件、値16件、コンパイル失敗を使う試験3件が通過した。
