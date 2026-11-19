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

## 配布用検証の準備を修正

初回は隔離作業ツリーのRust 119件が通過した。検証用コマンドにVueのViteだけを指定したため、同梱対象の表示フレームが準備されず、サーバーバイナリの組み立てで停止した。隔離作業ツリーの生成物を元のコミットから復元し、製品のbuildと同じVue型検査、Vite、表示フレーム生成の三つを実行するよう検証コマンドを修正した。 [初回ログ](external-fixed-project-file-save-r1.log) [証跡](external-fixed-project-file-save-r1.json)

```text
error: couldn't read `crates/server/src/runtime/../../../../web/dist/display/static.html`: No such file or directory (os error 2)
error: could not compile `sodashitsu-server` (lib) due to 3 previous errors
smoke: fail (exit 101)
```

## 配布用ビルドの受け入れ

隔離したコミット `e62f63d`、専用HOMEでRust 119件、Chromium 24件、実HTTPプロセス結合1件が通過した。生成した全Web資産が対象コミットと一致し、恒久スモーク52件の設定を検証前の状態へ復元した。 [最終ログ](external-fixed-project-file-save-r2.log) [証跡](external-fixed-project-file-save-r2.json)

- AC1 固定読取りの票の版から既存ファイルへ保存し、保存後の本文と版を読み戻した。
- AC2 物理PJと子の差し替え、安定ハンドルの不一致、通常の読み取り票、リンクと管理位置を拒否した。
- AC3 許可拒否、開始前の期限、コミット開始後の待機期限、実置換と後処理失敗を区別した。
- AC4 既存のファイル操作、通常Web編集と競合時の下書き保持、実HTTPの認証・再ログイン・再起動・再送拒否を確認した。

```text
smoke: pass (exit 0)
```

## 最終版照合の期限とファイルの差し替え

最終の版照合が終わった直後に待機期限を経過させた。コミット区間は実処理が所有したまま、権限の判定前に期限切れを検出した。対象を変更せず、一時領域を回収した。この期限ガードを外した負対照では、期限が切れたあとに書き換えが成功して試験が失敗した。

```text
   Compiling sodashitsu-workspace-files v0.1.0 (/workspaces/sodashiitsu-rust/crates/workspace-files)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.20s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-workspace-files/bdf90b29f1600a7a/out/sodashitsu_workspace_files-bdf90b29f1600a7a)

running 1 test
test fs::write::tests::scoped_save_refuses_permission_when_final_recheck_exhausts_the_deadline ... FAILED

failures:

---- fs::write::tests::scoped_save_refuses_permission_when_final_recheck_exhausts_the_deadline stdout ----

thread 'fs::write::tests::scoped_save_refuses_permission_when_final_recheck_exhausts_the_deadline' (2716562) panicked at crates/workspace-files/src/fs/write/tests.rs:312:5:
assertion `left == right` failed
  left: Ok(Version { bytes: 64 })
 right: Err(TimedOut)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    fs::write::tests::scoped_save_refuses_permission_when_final_recheck_exhausts_the_deadline

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 42 filtered out; finished in 1.00s

error: test failed, to rerun pass `-p sodashitsu-workspace-files --lib`
```

一時ファイルの準備後にルートまたは子を差し替えた場合は、元の対象と置換先の両方がそのままで、置換効果はなし。読み取り後に属性のみを変更した場合、ハードリンクを加えた場合、同じ位置をシンボリックリンクにした場合も処理を拒否した。固定保存に絞った9件が通過した。

最終修正コミット `890aab1` の配布用ビルドを隔離して再検証した。Rust 121件、Chromium 24件、実HTTPプロセス結合1件が通過した。最終版照合の期限、物理ルート・子と属性・リンクの差し替え、通常Web編集の競合・状態照会を確認した。生成したWeb資産は対象コミットと一致した。 [最終ログ](external-fixed-project-file-save-r3.log) [証跡](external-fixed-project-file-save-r3.json)

```text
smoke: pass (exit 0)
```
