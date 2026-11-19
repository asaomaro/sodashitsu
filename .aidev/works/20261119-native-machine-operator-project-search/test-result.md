# 検証 — 接続先プロジェクトの検索

## 固定ルートの走査

Rustのファイル操作32件が通過した。通常検索と同じ名前・本文・大文字小文字の判定と、サブディレクトリ内の結果を確認した。物理ルートの置換を拒否し、訪問した子が一時的に失効したことを保持した。子の観測フラグだけを外すと元に戻ったルートで検索を続行でき、検証が失敗した。

```text
running 1 test

thread 'tokio-rt-worker' (2408655) panicked at crates/workspace-files/src/fs/search.rs:423:13:
assertion `left == right` failed
  left: Ok(())
 right: Err(Changed)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'fs::search::tests::scoped_search_remembers_a_child_name_mismatch_after_the_root_returns' (2408654) panicked at crates/workspace-files/src/fs/search.rs:428:10:
called `Result::unwrap()` on an `Err` value: Internal
test fs::search::tests::scoped_search_remembers_a_child_name_mismatch_after_the_root_returns ... FAILED

failures:

failures:
    fs::search::tests::scoped_search_remembers_a_child_name_mismatch_after_the_root_returns

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 31 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-workspace-files --lib`
```

## Bの現在の専用検索

コーデック2件と既存の本文・一覧を含むBの6件が通過した。入力の引用符付き相対位置と256バイトの検索語、最大100件・4096バイトの位置と500バイトのスニペットを運んだ。正しい子と名前・内容のリテラル検索、別Actorとrunの拒否、取得後の失効を確認した。相関を外した負対照では大小文字の異なる結果を受け入れて失敗した。

```text
running 1 test

thread 'machine_operator::project_search::tests::operator_project_search_rejects_a_foreign_filter_or_foreign_result_path' (2416878) panicked at crates/tasks/src/machine_operator/project_search.rs:267:13:
case_sensitive
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test machine_operator::project_search::tests::operator_project_search_rejects_a_foreign_filter_or_foreign_result_path ... FAILED

failures:

failures:
    machine_operator::project_search::tests::operator_project_search_rejects_a_foreign_filter_or_foreign_result_path

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 54 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tasks --lib`
```

## 操作元の実行とCLI

サーバとCLIのコンパイル、専用ソケットのコーデック、ローカル実PTYからの接続先検索が通過した。通常paneでは専用検索を拒否した。

## 実OpenSSHとCLIの開発時確認

隔離した実A/Bと4個の実PTYで、RustとNodeの拡張を各2回実行した。Bだけのファイル名と本文の検索が計8回成功した。本文・一覧・検索は同じ容量を使い、停止・引受の終了・物理ルートの差し替え・切断後の検索を拒否した。

## 配布用ビルドの受け入れ

切り離したコミット `cf516c7` を専用HOMEで検証した。Rust 116件、Node.js SDK 14件、実プロセス結合4種が通過した。恒久スモーク52件の設定は検証後に復元し、隔離した作業ツリーに追跡差分が残っていないことを確認した。 [生ログ](external-machine-operator-project-search-r1.log) [証跡](external-machine-operator-project-search-r1.json)

- AC1 同梱CLIと現在の担当で検索でき、通常ペインと失効後の受付を拒否した。
- AC2 元のActor、引受、runと物理ルートを照合した。子で途中失効を観測した場合、ルートを元に戻しても部分結果を返さなかった。
- AC3 リテラルな名前と本文、大小文字、ルートと子、応答上限、途中打ち切り、越境拒否を確認した。
- AC4 検索条件と結果の相関、本文・一覧・検索の共有枠、停止と回線回収を確認した。
- AC5 RustとNode.jsの拡張が依頼した4つの実PTYから、実OpenSSH経由で名前と本文を計8回検索した。Aに同じ検索語を含む別ファイルを配置し、Bの結果だけを返すことを確認した。既存の本文と一覧、追加指示、起動承認、通常ブリッジを再検証した。

```text
smoke: pass (exit 0)
```

## 子ディレクトリの列挙後の差し替え

列挙後に子を同名の別ディレクトリへ差し替え、固定したPJルートには変更を加えなかった。元の子のFDで項目を取得する修正は結果を破棄した。列挙後に再び相対パスを開く負対照では、置換した子を検索して失敗した。

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.06s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-workspace-files/bdf90b29f1600a7a/out/sodashitsu_workspace_files-bdf90b29f1600a7a)

running 1 test
test fs::search::tests::scoped_search_cannot_switch_children_after_enumerating_names ... FAILED

failures:

---- fs::search::tests::scoped_search_cannot_switch_children_after_enumerating_names stdout ----

thread 'tokio-rt-worker' (2508881) panicked at crates/workspace-files/src/fs/search.rs:487:13:
assertion `left == right` failed
  left: Ok(())
 right: Err(Changed)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'fs::search::tests::scoped_search_cannot_switch_children_after_enumerating_names' (2508880) panicked at crates/workspace-files/src/fs/search.rs:497:10:
called `Result::unwrap()` on an `Err` value: Internal


failures:
    fs::search::tests::scoped_search_cannot_switch_children_after_enumerating_names

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 33 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-workspace-files --lib`
```

修正後の配布用コミット `eaa452d` を専用HOMEで検証した。Rust 117件、Node.js SDK 14件、実プロセス結合4種が通過した。4つの実PTYのそれぞれで、名前と本文を計8回検索した。Aの同一相対位置に別内容を置いてもBの結果を返した。Bに101行の一致を置き、4つの同梱CLIが100件と `limited: true` を返した。本文と一覧、共有枠、停止・切断後の拒否も通過した。 [最終ログ](external-machine-operator-project-search-r2.log) [証跡](external-machine-operator-project-search-r2.json)

```text
smoke: pass (exit 0)
```

## 子FDを開いた直後に観測した失効

元から存在しない子と、開いたFDの初回照合で子の名前が消えた場合は、どちらもファイルシステムからNotFoundを受け取る。後者だけに失効を記録する。初回照合にフラグを渡さない負対照では、開いた子の失効が記録されず失敗した。

```text
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
warning: unused variable: `invalidation`
   --> crates/persist/src/file.rs:499:9
    |
499 |         invalidation: Option<&'op AtomicBool>,
    |         ^^^^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_invalidation`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-persist` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-persist --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.47s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-persist/7d1fbfffcca9bad0/out/sodashitsu_persist-7d1fbfffcca9bad0)

running 1 test
test file::tests::child_observation_distinguishes_missing_from_renamed_after_open ... FAILED

failures:

---- file::tests::child_observation_distinguishes_missing_from_renamed_after_open stdout ----

thread 'tokio-rt-worker' (2600707) panicked at crates/persist/src/file.rs:800:17:
assertion failed: observed.load(Ordering::Relaxed)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'file::tests::child_observation_distinguishes_missing_from_renamed_after_open' (2600706) panicked at crates/persist/src/file.rs:807:9:
assertion failed: matches!(outcome, Outcome::Finished(Ok(())))


failures:
    file::tests::child_observation_distinguishes_missing_from_renamed_after_open

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 31 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-persist --lib`
```

配布用コミット `5e5dfaf` で、初回の名前照合を含むRust 149件、Node.js SDK 14件、実プロセス結合4種が通過した。最初から開けない子は失効にせず、開いた子FDの初回照合で名前を失った場合は失効とした。実OpenSSHから名前・本文8件、打ち切り4件、一覧8件と本文読み取りの回帰も通過した。 [最終ログ](external-machine-operator-project-search-r3.log) [証跡](external-machine-operator-project-search-r3.json)

```text
smoke: pass (exit 0)
```
