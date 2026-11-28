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


## T2: 検証履歴

初回のserver関連試験は14 passed / 1 failed。4実子の試験が4件を一度に送ったため、独立したlookup2枠に先に当たり、全4件のPID待ちがtimeoutした。製品側の枠を緩めず、各PID markerを見てから次のopenを開始するfixtureへ修正する。失敗した試験固有のrelease markerを作って子を自然終了させ、panic時も解除するRAIIを追加する。これは全passの正例とは数えない。raw `terminal-files-t2-server.log`。

```
running 15 tests
test runtime::http::terminal_files::tests::candidate_count_and_byte_limits ... ok
test runtime::http::terminal_files::tests::bounded_encoding_and_strict_json ... ok
test runtime::http::terminal_files::tests::locality_override_and_unknown_auto ... ok
test runtime::terminal_files::lookup::tests::file_uri_rejects_raw_controls_before_url_normalization ... ok
test runtime::terminal_files::lookup::tests::cwd_diff_fallback_and_absolute_paths ... ok
test runtime::terminal_files::lookup::tests::file_uri_authority_escape_and_unc_are_checked ... ok
test runtime::terminal_files::opener::tests::delayed_timer_cannot_turn_a_post_deadline_failure_into_failed ... ok
test runtime::terminal_files::lookup::tests::file_uri_rejects_relative_name_even_when_normalization_finds_file ... ok
test runtime::terminal_files::opener::tests::four_reapers_are_bounded_and_stop_closes_admission ... ok
test runtime::terminal_files::opener::tests::refuses_executable_and_sensitive_names_on_both_sides_of_symlink ... ok
test runtime::terminal_files::tests::cancelled_lookup_retains_its_slot_until_worker_really_finishes ... ok
test runtime::http::terminal_files::tests::cancellation_around_acceptance_preserves_owned_effect ... ok
test runtime::http::terminal_files::tests::open_http_uses_owned_opener_once ... ok
test runtime::http::terminal_files::tests::owner_bound_prepare_quota_and_cancel ... ok
test runtime::http::terminal_files::tests::four_live_openers_remain_owned_through_stop_and_are_reaped ... FAILED

failures:

---- runtime::http::terminal_files::tests::four_live_openers_remain_owned_through_stop_and_are_reaped stdout ----

thread 'runtime::http::terminal_files::tests::four_live_openers_remain_owned_through_stop_and_are_reaped' (1498889) panicked at crates/server/src/runtime/http/terminal_files.rs:976:10:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::http::terminal_files::tests::four_live_openers_remain_owned_through_stop_and_are_reaped

test result: FAILED. 14 passed; 1 failed; 0 ignored; 0 measured; 1391 filtered out; finished in 5.07s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

PATH探索打切りのR1修正、受付前の確定失敗の状態、expired receiptの410、fixtureの回収を同じ最終候補へまとめて再検証する。この時点のT2は未完了。修正後の結果は次節に記録。


### T2 回帰修正の負対照

- PATH探索は実製品から呼ばれる `opener/program_search.rs` を直接#[path]で使うharness。上限判定の修正だけを戻して2 failed、復元後は正常found/absent/headlessも含む3 passed（`t2-search-{negative,positive}.log`）。

```
running 2 tests

thread 'runtime::opener::program_search::tests::oversized_path_search_is_unknown_instead_of_opener_unavailable' (1507321) panicked at /workspaces/sodashiitsu-rust/crates/server/src/runtime/terminal_files/opener/program_search.rs:35:9:
assertion `left == right` failed
  left: Some(None)
 right: None
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::opener::program_search::tests::oversized_path_search_is_unknown_instead_of_opener_unavailable ... FAILED

thread 'runtime::opener::program_search::tests::incomplete_path_search_is_unknown_instead_of_opener_unavailable' (1507320) panicked at /workspaces/sodashiitsu-rust/crates/server/src/runtime/terminal_files/opener/program_search.rs:30:9:
assertion `left == right` failed
  left: Some(None)
 right: None
test runtime::opener::program_search::tests::incomplete_path_search_is_unknown_instead_of_opener_unavailable ... FAILED

failures:

failures:
    runtime::opener::program_search::tests::incomplete_path_search_is_unknown_instead_of_opener_unavailable
    runtime::opener::program_search::tests::oversized_path_search_is_unknown_instead_of_opener_unavailable

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

- 同一ownerの期限openと受付前拒否の状態は実HTTPに依存するため、`Records::missing` のexpired判定と `fail_prepared` の修正だけを同時に戻してscoped release build。別試験で404対410、prepared対failedの2 failed、他16 passedを確認（`t2-receipt-negative.log`）。同じ新試験を使い、APIやfixtureを取り除いてはいない。

```
running 18 tests
test runtime::http::terminal_files::tests::candidate_count_and_byte_limits ... ok
test runtime::http::terminal_files::tests::locality_override_and_unknown_auto ... ok
test runtime::http::terminal_files::tests::bounded_encoding_and_strict_json ... ok
test runtime::terminal_files::lookup::tests::cwd_diff_fallback_and_absolute_paths ... ok
test runtime::terminal_files::lookup::tests::file_uri_authority_escape_and_unc_are_checked ... ok
test runtime::terminal_files::opener::program_search::tests::oversized_path_search_is_unknown_instead_of_opener_unavailable ... ok
test runtime::terminal_files::lookup::tests::file_uri_rejects_raw_controls_before_url_normalization ... ok
test runtime::terminal_files::opener::program_search::tests::complete_search_distinguishes_found_from_absent_and_headless ... ok
test runtime::terminal_files::opener::tests::delayed_timer_cannot_turn_a_post_deadline_failure_into_failed ... ok
test runtime::terminal_files::lookup::tests::file_uri_rejects_relative_name_even_when_normalization_finds_file ... ok
test runtime::terminal_files::opener::program_search::tests::incomplete_path_search_is_unknown_instead_of_opener_unavailable ... ok
test runtime::terminal_files::opener::tests::four_reapers_are_bounded_and_stop_closes_admission ... ok
test runtime::terminal_files::opener::tests::refuses_executable_and_sensitive_names_on_both_sides_of_symlink ... ok
test runtime::terminal_files::tests::cancelled_lookup_retains_its_slot_until_worker_really_finishes ... ok
test runtime::http::terminal_files::tests::owner_bound_prepare_quota_and_cancel ... FAILED
test runtime::http::terminal_files::tests::open_http_uses_owned_opener_once ... FAILED
test runtime::http::terminal_files::tests::four_live_openers_remain_owned_through_stop_and_are_reaped ... ok
test runtime::http::terminal_files::tests::cancellation_around_acceptance_preserves_owned_effect ... ok

failures:

---- runtime::http::terminal_files::tests::owner_bound_prepare_quota_and_cancel stdout ----

thread 'runtime::http::terminal_files::tests::owner_bound_prepare_quota_and_cancel' (1520400) panicked at crates/server/src/runtime/http/terminal_files.rs:576:9:
assertion `left == right` failed
  left: 404
 right: 410
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::http::terminal_files::tests::open_http_uses_owned_opener_once stdout ----

thread 'runtime::http::terminal_files::tests::open_http_uses_owned_opener_once' (1520399) panicked at crates/server/src/runtime/http/terminal_files.rs:814:13:
assertion `left == right` failed
  left: String("prepared")
 right: "failed"


failures:
    runtime::http::terminal_files::tests::open_http_uses_owned_opener_once
    runtime::http::terminal_files::tests::owner_bound_prepare_quota_and_cancel

test result: FAILED. 16 passed; 2 failed; 0 ignored; 0 measured; 1391 filtered out; finished in 2.26s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

`mod.rs` は `t2-records-fixed-source.rs` とのcmp一致をroot確認。探索helperも固定sourceとのcmp一致を確認し、復元後の最終positiveでも確認した。


### T2 最終結果: pass

- `cargo test --release --locked -p sodashitsu-server --lib terminal_files` — 18 passed / 0 failed。raw `t2-final-positive.log`。
- 同じ保存binaryから `terminal_locality_uses_normalized_addresses_and_loopback_only` — 1 passed。raw `t2-final-ip-positive.log`。実アドレスのmapped IPv6/zone/loopbackと手動local/remote、未知autoを確認。
- 計19件にはT1のserver8件も含むため、T1と重複加算しない。PATH用harness3件や負対照16件の成功も最終18件と重複する。
- 起動argvと1回受付、実行bitとsuffix拒否、spawn失敗、受付前取消→起動0、受付後のHTTP待機中断でも起動1、受付から2秒とspawnから2秒の分離、timer遅延時の観測、実4子の上限・stop後生存・release後reapを確認。全て隔離shell/process/PTYで、実デスクトップと稼働serverは操作しない。
- 最終保存binary: `.git/aidev-notification-fixtures/terminal-files-t2-final-positive`、root確認SHA-256 `acbebd045a4584514aad52c6e71d1ee644796890dae7ba1d529971ba8af50d89`。source復元cmpとfmt check成功。
- 独立T2 taskcheckはR1 1件→修正後R2 0件。全体cross/fresh finalはT5後。

```
running 18 tests
test runtime::http::terminal_files::tests::candidate_count_and_byte_limits ... ok
test runtime::http::terminal_files::tests::bounded_encoding_and_strict_json ... ok
test runtime::http::terminal_files::tests::locality_override_and_unknown_auto ... ok
test runtime::terminal_files::lookup::tests::cwd_diff_fallback_and_absolute_paths ... ok
test runtime::terminal_files::lookup::tests::file_uri_rejects_raw_controls_before_url_normalization ... ok
test runtime::terminal_files::lookup::tests::file_uri_rejects_relative_name_even_when_normalization_finds_file ... ok
test runtime::terminal_files::opener::program_search::tests::incomplete_path_search_is_unknown_instead_of_opener_unavailable ... ok
test runtime::terminal_files::opener::program_search::tests::oversized_path_search_is_unknown_instead_of_opener_unavailable ... ok
test runtime::terminal_files::opener::tests::delayed_timer_cannot_turn_a_post_deadline_failure_into_failed ... ok
test runtime::terminal_files::lookup::tests::file_uri_authority_escape_and_unc_are_checked ... ok
test runtime::terminal_files::opener::program_search::tests::complete_search_distinguishes_found_from_absent_and_headless ... ok
test runtime::terminal_files::opener::tests::refuses_executable_and_sensitive_names_on_both_sides_of_symlink ... ok
test runtime::terminal_files::opener::tests::four_reapers_are_bounded_and_stop_closes_admission ... ok
test runtime::terminal_files::tests::cancelled_lookup_retains_its_slot_until_worker_really_finishes ... ok
test runtime::http::terminal_files::tests::open_http_uses_owned_opener_once ... ok
test runtime::http::terminal_files::tests::owner_bound_prepare_quota_and_cancel ... ok
test runtime::http::terminal_files::tests::four_live_openers_remain_owned_through_stop_and_are_reaped ... ok
test runtime::http::terminal_files::tests::cancellation_around_acceptance_preserves_owned_effect ... ok

test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 1391 filtered out; finished in 2.28s
```

T1・T2は対応するサーバー範囲を検証した。本文/SSH・配布Vue・ブラウザーの保存/フォーカスの受入はT3〜T5が残るため、work全体のACや親移行の進捗率をここでは受入済みにしない。

### T3 初回実行と不具合の再現（検証中）

- `t3-fetch-negative.log` の31件は全体成功ではない。directのFetch Metadata拒否試験が失敗し、実B/A muxの2件が60秒を越えて停止した。試験プロセスだけをSIGINTで終了した。停止した2件は成功数に含めない。
- 保存した同じbinaryを個別実行した `t3-fetch-direct-negative.log` で、`Sec-Fetch-Site: none` の要求が実際に200となることを確認した（期待400、0 passed / 1 failed）。direct側をsingle same-originだけ許す実装へ修正した。A側も欠落しており、修正前の実muxによる別の負対照を取得中。
- mux停止は認証所有gate内で `OwnedIo::poll_write/poll_flush` が同じactor/session/watchを再取得する問題。rootがAuthService・Actor・HTTP Guard・OwnedIoの実ソースを照合した。専用downloadでguard登録済みのwrite/flushだけ外側の認可を使い、通常チャネル・未登録時・読み取りの検査は維持する修正を入れた。`t3-bfix-afetch-negative.log` の修正後実行で停止解消を検証中。型検査だけではこの問題を検出できなかった。
- 上記ログは `.git/aidev-notification-fixtures/`。正対照、独立R2、配布版の受入が済むまでT3を完了扱いしない。

T3中間実行 `t3-bfix-afetch-negative.log` は **30 passed / 1 failed、2.32秒**。B専用muxのactor・単回取得・WS失効試験とdirect修正後の試験は終了した。A未修正の実mux試験だけが次の期待どおり失敗した。初回の停止と同じ試験が修正後に終了したことを確認したが、Aの残りのassertionはこの負対照では実行されていない。

```text
---- runtime::machines::scope::tests::terminal_file_download_relay_uses_remote_scope_and_fixed_length stdout ----
assertion `left == right` failed: site=cross-site
  left: 200
 right: 403
test result: FAILED. 30 passed; 1 failed; 0 ignored; 0 measured; 1393 filtered out; finished in 2.32s
```

T3の境界試験として、GuardedIoの15秒idleと全体期限、空本文と未完了本文、A Managerのヘッダー未確定中の取消・期限・停止後のdrain待機を追加した。未完了本文のshutdown戻り値自体は内側IOの成功を返せるため、試験では必須のfailed/io_failed・sent禁止を判定する。これは製品コードの変更ではない。

既存artifactの実IO deadline試験 `deadline_returns_to_caller_without_claiming_started_work_has_finished` は同じrelease binaryで再実行し **1 passed、5.01秒**（`t3-io-deadline.log`）。download専用の別時計・IO engineは追加しない。

T3完了時にもTLS確立後の公開HTTP、blocked IOと輸送の複合停止、実Chromium/OpenSSHによる配布本文の保存・大容量・HTML非実行はT5の結合受入として残す。Managerだけの試験をヘッダー待ち中の実SSH転送全体の検証とは呼ばない。各層の成功数は、同じ最終binaryの関連filterを実行してから確定する。

### T3 最終結果: pass（サーバー境界）

- `cargo test --release --locked -p sodashitsu-server --lib terminal_file` — **36 passed / 0 failed**、2.34秒。raw `t3-final-positive.log`。最終リンクは3分50秒。実direct HTTPとB/A mux、同名別内容、目的・actor・WS・一回消費、Fetch Metadataと未消費、B sent/A flush前の取消と対象不一致拒否、空本文、backpressure中取消・WS失効、期限・枠の保持を含む。
- 同じ保存binaryの `runtime::http::machines::relay::tests` — **7 passed**、`runtime::machines::proxy::tests` — **2 passed**、`terminal_locality_uses_normalized_addresses_and_loopback_only` — **1 passed**。raw `t3-{relay-adapter,proxy-adapter,locality}.log`。serverの異なる関連試験は計46件。T1/T2の再実行分を進捗に重複加算しない。
- protocol `cargo test --release --locked -p sodashitsu-protocol --features json --lib terminal_files` — **3 passed**（`t3-protocol-final.log`）。machines `cargo test --release --locked -p sodashitsu-machines --test wire terminal_file_channel_has_strict_wire_name_and_capability` — **1 passed**（`t3-wire.log`）。artifactsのopaque hold — **1 passed**（`t3-io-hold.log`）、同じrelease binaryの既存実IO deadline — **1 passed**（上記）。T3の関連範囲は計52件。0件filterを成功件数に加算しない。
- rootが保存binaryのSHA-256を直接確認: positive `.git/aidev-notification-fixtures/terminal-files-t3-final-positive` は `29c8e2ed950a267ed660b16c8b3ff9e9d78fd508c8daf24bd7ed1a226ee6637f`。B修正後/A未修正のnegative `t3-bfix-afetch-negative-binary` は `26cb9919c075076ff731494f4809c27a2c28dd8a1f3c90ee73be2afffd65962c`。
- Fetch Metadataの修正後sourceは保存したfixed sourceとcmp一致。fmt check、diff check、独立taskcheck R2は成功。型検査の成功を試験件数に含めず、最終compile開始後はsource/testsを凍結した。
- T3に対応するサーバー境界を完了した。T4 VueとT5配布結合・cross・固定commit smoke・fresh finalは未完了であり、work全体のACはまだ受け入れない。

## T4: Vueの候補・操作・入力（検証中）

- native候補と描画: `cd web && pnpm exec vitest run tests/terminal-file-links.test.ts tests/terminal.test.ts` — **18 passed**、2ファイル（`t4-native-unit.log`）。原典の候補規則、native幅とUTF16境界、折返し/alternate buffer、OSC8優先、無効URIのplain禁止、上限・途切れ行・描画中snapshot非公開を確認。
- 探索の直列化: `cd web && pnpm exec vitest run tests/terminal-file-link-controller.test.ts` — **2 passed**。古い探索が実際に終わるまで新しい探索を実行せず、待機中に失効した探索を開始しない実製品controllerの試験。画面のフォーカス・クリック・ブラウザー保存そのものの受入ではない。
- 相互の型の確認のためT4で限定的に `pnpm typecheck` を実施し、次の型エラーを修正後に成功した。端末の非リアクティブ変数への参照をtemplateから `openVisibleLinks()` へ移した。修正後は同じ差分の単独typecheckを重ねず、T5のbuildに含まれる確認を使う。raw `t4-ui-typecheck.log`（担当の/tmpログをrootが.git内へ保存）。

```text
$ vue-tsc --noEmit
src/components/TerminalPane.vue(309,608): error TS2339: Property 'buffer' does not exist on type 'never'.
src/components/TerminalPane.vue(309,639): error TS2339: Property 'buffer' does not exist on type 'never'.
[ELIFECYCLE] Command failed with exit code 2.
```

Client/FIFOの局所検証、T4独立点検、T5の配布結合は継続中。

Client/FIFOの初回局所検証は `cd web && pnpm exec vitest run tests/client.test.ts tests/terminal-file-api.test.ts tests/dropped-file.test.ts tests/machine-scope.test.ts` で **185 passed**（`t4-api-unit.log`）。同時変更を含む結線後の `vue-tsc --noEmit` も成功（`t4-api-typecheck.log`）。単独tscはVue moduleを解決できず失敗したため正式コマンドへ戻した。担当は初期draftのTS2367を修正したが生出力を保存していないと申告した。この初期型エラーはraw証拠が欠けるため、再現済み・負対照済みとは扱わない。現在の正式型検査とunit成功を根拠とする。

T4独立R1は指摘0件。rootが原典とのprovider callback境界の不一致を別途見つけたため修正中。APIの境界補強も同じタスク内でまとめ、修正後の局所unitと独立R2を通してからT4を閉じる。T4 draftの元パスURIではraw trimを除き、manual localの照合をopener infoから独立させた。

### T4 provider競合の負対照と復元

実製品 `LatestProviderResponses` の世代判定だけを外し、同じcontroller試験を実行した。古い成功・古い失敗・paint/close後の応答の3件が失敗した（raw `t4-provider-negative.log`）。模擬の別実装ではなく、TerminalPaneが使うsourceを直接変更した負対照。

```text
FAIL tests/terminal-file-link-controller.test.ts > xterm provider responses > does not deliver an older resolve after a newer result
AssertionError: expected [ 'new', 'old' ] to deeply equal [ 'new' ]
FAIL tests/terminal-file-link-controller.test.ts > xterm provider responses > does not deliver an older reject after a newer result
AssertionError: expected [ 'new', undefined ] to deeply equal [ 'new' ]
FAIL tests/terminal-file-link-controller.test.ts > xterm provider responses > suppresses an answer invalidated by a paint or close
AssertionError: expected [ 'old' ] to deeply equal []
Tests 3 failed | 2 passed (5)
```

修正後に `cmp web/src/terminal-file-link-controller.ts .git/aidev-notification-fixtures/t4-provider-fixed.ts` 一致をroot確認し、同じ `pnpm exec vitest run tests/terminal-file-link-controller.test.ts` で **5 passed**（`t4-provider-positive.log`）。型検査の生出力と同様、担当の/tmpからrootが.git内へrawと固定sourceを保存した。

### T4 最終結果: pass（画面と入力の実装境界）

- native関連 **18 passed**、controller **5 passed**、API/Client/FIFO/drop/machine **185 passed**、計 **208件の異なる関連unit**。初回controller2件、API185件の反復成功を重複加算しない。後者の最終rawは `t4-api-r1fix-unit.log`。
- 元パス257MiBがコピー上限に掛からず同じ入力FIFOの前後を保つこと、全件照合不成立時のコピー、URIだけのディレクトリ、取消時コピーなし、選択変更後の元接続cancel、SSHの固定URLとcap拒否をClient試験で確認した。
- 最新のClient/Vue結線後に `cd web && pnpm exec vue-tsc --noEmit` 成功（`t4-api-r1fix-typecheck.log`、正常時は出力なし）。Vue templateの初回型エラー、provider競合の負対照は上に残した。diff check、独立R2は指摘0件。
- T4のコードと局所検証を完了した。実Chromiumの修飾クリック、modal内の実キー・focus、専用窓、native download保存、実SSH/TLS・PTYと停止の結合、全体unitと配布asset照合はT5で実行する。208件だけでAC全体やブラウザー受入を宣言しない。
