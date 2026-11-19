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
