# テスト結果: 端末のファイルを開き、取得し、元の場所を使う

## T1: 候補照合・操作準備・保持FD

- server関連: `cargo test --release --locked -p sodashitsu-server --lib terminal_files` — 8 passed。raw `terminal-files-t1-final.log`。通常/bin/shの隔離PTYからの相対cwd、URI/FileList一致と不一致、256MiB超の用途別準備、所有WSの8枠、別WS取消拒否、grant失効、prepared期限の410と終端最古破棄後404、停止後の実収束までのlookup枠保持を確認。
- artifacts絶対パス: 保存したrelease正例binaryの `absolute_selection` — 2 passed（raw `terminal-files-t1-artifacts.log`）。論理symlink差替え・保持FD、FIFOの本文用open拒否。
- protocol: 保存したrelease正例binaryの `terminal_files` — 1 passed（raw `terminal-files-t1-protocol.log`）。重複/未知フィールド/必須nullableの境界。
- `cargo fmt -- --check`、`git diff --check` — pass。新しいdebug/全量targetは作っていない。検証中の `cargo fmt` 誤実行は申告され、対象外の追跡ファイルに変更がないことをrootも確認。以後は対象ファイルのみ整形してcheckした。
- T1関連は11件。URI用harness4件、保存済み旧server6件の再実行は同じ試験のため重複加算しない。最終server8件には修正後のURI回帰2件も含む。

```
running 8 tests
test runtime::http::terminal_files::tests::candidate_count_and_byte_limits ... ok
test runtime::http::terminal_files::tests::bounded_encoding_and_strict_json ... ok
test runtime::terminal_files::lookup::tests::cwd_diff_fallback_and_absolute_paths ... ok
test runtime::terminal_files::lookup::tests::file_uri_authority_escape_and_unc_are_checked ... ok
test runtime::terminal_files::lookup::tests::file_uri_rejects_raw_controls_before_url_normalization ... ok
test runtime::terminal_files::lookup::tests::file_uri_rejects_relative_name_even_when_normalization_finds_file ... ok
test runtime::terminal_files::tests::cancelled_lookup_retains_its_slot_until_worker_really_finishes ... ok
test runtime::http::terminal_files::tests::owner_bound_prepare_quota_and_cancel ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1390 filtered out; finished in 0.24s
```

最終server正例binaryは `.git/aidev-notification-fixtures/terminal-files-t1-final-positive`、root確認SHA-256 `d0fcd5d70fad9556054fc55b87c5688edeee006b4e1709e43d49eb2b816c56e6`。artifact/protocolはそれぞれ `cargo test --release --locked -p sodashitsu-artifacts absolute_selection` と `cargo test --release --locked -p sodashitsu-protocol --features json --lib terminal_files` でビルドした同一sourceの保存バイナリを再利用。

## 失敗の証跡

T1独立点検で相対file URIの補正を発見。rootはraw controlの除去も一次sourceで確認した。実際のlookup.rsを#[path]でincludeし、同じrelease依存を用いる小型rustc harnessで、修正箇所だけを戻した同じ試験を実行した。別parserのコピーやmockは使用していない。raw `t1-uri-negative.log`。

```
$ .git/aidev-notification-fixtures/t1-lookup-harness file_uri_rejects --nocapture
running 2 tests

thread 'runtime::lookup::tests::file_uri_rejects_raw_controls_before_url_normalization' (1439807) panicked at /workspaces/sodashiitsu-rust/crates/server/src/runtime/terminal_files/lookup.rs:257:9:
assertion failed: get(&candidate(CandidateKind::FileUri, &value), None).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::lookup::tests::file_uri_rejects_relative_name_even_when_normalization_finds_file' (1439808) panicked at /workspaces/sodashiitsu-rust/crates/server/src/runtime/terminal_files/lookup.rs:250:9:
assertion failed: get(&candidate(CandidateKind::FileUri, &value), None).is_err()
test runtime::lookup::tests::file_uri_rejects_relative_name_even_when_normalization_finds_file ... FAILED
test runtime::lookup::tests::file_uri_rejects_raw_controls_before_url_normalization ... FAILED

failures:

failures:
    runtime::lookup::tests::file_uri_rejects_raw_controls_before_url_normalization
    runtime::lookup::tests::file_uri_rejects_relative_name_even_when_normalization_finds_file

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.00s
```

復元後 `cmp crates/server/src/runtime/terminal_files/lookup.rs .git/aidev-notification-fixtures/t1-uri-fixed-source.rs` は一致。harnessのlookup4件pass（`t1-uri-positive.log`）後、期限・終端枠の新しい試験も加えて統合server8件を再ビルドして通した。

## 受け入れ基準ごとの判定

T1時点はサーバー部品の検証。AC1/AC3/AC4の対応部分を確認したが、このwork全体のACはまだ受入しない。T2のOS起動、T3の本文/SSH、T4の配布Vue、T5の実ブラウザー結合が未完了。

## 起動確認（smoke）

最終候補のT5コミット後、test工程で固定コミットを別worktreeにチェックアウトして実行する。T1時点では未実施。

## 未検証の穴（skip / 環境不足）

- T1 HTTP fixtureは実PTYと通常shell、内部登録した現在connection grantを用いる。実WebSocketを張る配布Vue/SSHの結合確認はT5に残す。
- OSで開く処理、専用HTTP/mux streamと最終flush、配布UI、他OS/実機/正式性能測定はT1の合格数に含めない。
