# テスト結果: 端末のファイルを開き、取得し、元の場所を使う

最終レビュー第1回の二指摘によりcodingへ戻した。以下のC2結果は履歴として保持する。数字のみの区切り付きパスとディレクトリ権限を是正したC3の局所回帰・配布確認・固定コミットsmokeが揃うまでは、最終受入は保留する（D26）。

C3の製品修正は `71b0cc48`、通知の観測先だけを直した試験修正は `a0548e45`。両コミット間の `crates/`・`web/src/`・`web/dist/` は同一で、C3 binaryをそのまま固定smokeへ使う。最終判定は末尾のC3受入記録を参照。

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

## T5: 配布候補と全体検証

### 候補・全体unit

- C1: Web全体 `pnpm test` — **721 passed / 53 files**（`t5-web-unit.log`）。`pnpm build`（vue-tsc内包）成功（`t5-web-build.log`）。配布 `soda` SHA256 `8f1309111647368dc3710e3dd86ff03beab1035fcae22e32a0af51c8ae7357eb`、`sodactl` `d22dda70b7188b7130859a45a78edfe5a84014e2b09f2f53262f5d97f9f1442e`。C1 sodaは保存した。C1の受入だけで最終候補を受入済みにしない。
- D24の修正後、Web全体 `pnpm test` — **722 passed / 53 files**（`t5-web-unit-final.log`）、`pnpm build` 成功（`t5-web-build-final.log`）。実製品変更があったための再実行であり、変更のない全体試験は反復していない。
- C2: D23のHTTP入力是正と新assetを含む `cargo build --release --locked -p sodashitsu-server --bin soda -p sodactl` 成功（`t5-release-build-c2.log`）。soda SHA256 **`9dc4f40b26eebda687be951c6d2d99e762ae6edbe2f2b53e63e70a09fcde9da1`**、sodactlはC1と同じ。生成assetのSHAは `t5-web-assets-final.sha256` に固定しrootが再照合した。browser fixtureも配信JSと同じ生成物を照合する。
- 関連Rust crate `cargo test --release --locked -p sodashitsu-artifacts -p sodashitsu-machines -p sodashitsu-protocol --features sodashitsu-protocol/json` — **253 passed / 0 failed**（unit/integration/docの非0件を集計、`t5-core-tests.log`）。空のdoc/test filterを加算しない。

### server全体試験の失敗と切分け

T3の保存binary（同じRust実装、旧Web asset内包）を `--test-threads=4` で全件一回実行した。**1411 passed / 4 failed / 15 ignored、384.74秒**（`t5-server-unit.log`）。同時期にrelease buildも実行したが、負荷を原因と断定しない。Web配布の受入はこの旧asset binaryで行っていない。

```text
thread 'runtime::bridge::local_tui::tests::private_local_tui_tab_edits_require_the_displayed_tab_and_all_running_panes' (1727381) panicked at crates/server/src/runtime/bridge/local_tui/tests.rs:322:9:
unexpected terminal tab edit response for /api/v1/terminal/zoom-tab

thread 'runtime::http::work::operator::tests::launch::actual_operator_launch_once_after_commit_and_supports_other_panes' (1732177) panicked at crates/server/src/runtime/http/work/operator/tests/launch.rs:219:49:
called `Result::unwrap()` on an `Err` value: StateInUse

thread 'runtime::panes::hub::topology::tests::reports::notification_ws::notification_live_ws_reports_only_current_waiting_on_the_same_pty_run' (1740403) panicked at crates/server/src/runtime/panes/tests/notification_ws.rs:482:5:
assertion `left == right` failed

thread 'runtime::panes::hub::topology::tests::reports::pane_question_socket::actual_pane_socket_ask_validates_both_lines_and_retracts_on_disconnect' (1740712) panicked at crates/server/src/runtime/panes/tests/pane_question_socket.rs:99:10:
called `Result::unwrap()` on an `Err` value: Elapsed(())

test result: FAILED. 1411 passed; 4 failed; 15 ignored; 0 measured; 0 filtered out; finished in 384.74s
```

初回の完全なrawにはthread IDと通知の実UUID・時刻も残る。通知失敗は、実際の通知にoccurred_atがあり、期待JSONに無い差だった。単独で4件だけ再実行し、operatorとpane socketは成功、local_tui/notificationは同じ失敗。さらにT1保存binaryでも後者2件が同じ失敗（`t5-server-failures-rerun.log`、`t5-t1-baseline-rerun.log`）。T2/T3の退行とは扱わないが、D23で既存契約の到達順と試験を最小是正した。

修正後はsource固定・独立taskcheck後にserver test binaryを一回構築し保存した（`t5-server-fixed-positive` SHA256 **`4fe0e266b30c4481565f2c2298d5fbd4230c59368e28eb302400cef9d1754176`**）。上の4件は同じ新binaryでそれぞれ **1 passed**（`t5-server-fixed-four.log`）。同じbinaryのterminal_file **36 passed**、relay **7 passed**、proxy **2 passed**、IP **1 passed**（`t5-server-fixed-terminal.log`、`t5-fixed-{relay,proxy,locality}.log`）。修正済みの4件と関連範囲を確かめ、通った全1430件を二重に流していない。初回全体を最初からgreenだったと書き換えず、非ignoredの異なる1415件が最終的に成功した根拠を区別する。

15 ignoredは、Node/Rust拡張SDKの実transport 2件（絶対実行ファイル指定）、sodactlを使うmachine publication 6件、OpenSSH import/handoff/install/history/previewのバックエンド6件、独立管理preview smoke 1件。これらの独立fixture入口を通常の全unit内で起動していない。今回のファイル操作用OpenSSH/TLSとは別のsurfaceとして未実施を保持し、0 skippedとは記録しない。

### 長い元パスの負対照

現実に可能な階層長とURI/成功logical pathを同じ値に揃えたClient試験で、修正前はコピーPOSTが3件生じた。

```text
FAIL tests/client.test.ts > does not copy matched URI files when their quoted paths exceed the input limit
AssertionError: expected [ { …(2) }, { …(2) }, { …(2) } ] to have a length of +0 but got 3
Tests 1 failed | 166 skipped (167)
```

raw `t5-long-uri-consistent-negative.log`（17:18:53）、固定sourceへ復元cmp後 `t5-long-uri-consistent-positive.log`（17:19:11）で同じ1件成功。copy0・入力0・input_limit通知を確認。これは選択filterで他166件を実行しない表示であり、全体のignoredへ加算しない。先行の4関連ファイル **186 passed**（`t5-long-uri-positive.log`）と修正後Web全体722件も成功。rootが現在client.tsと保存した固定sourceのcmp一致を確認し、asset生成とnegative実行が重なっていないことを開始時刻で確認した。

### C2の実TLS・OpenSSHプロセス

`python3 scripts/smoke_terminal_files_tls.py <C2 soda> <C2 sodactl>` — 成功（`t5-terminal-files-tls-c2.log`）。private CA、通常HTTPS/WSS、実PTY・file FDで固定長/空bodyのbytes・headers・sent、64MiBの低速受信中の明示取消、所有WS失効、pane run停止と新run、server停止を観測した。

```text
TLS fixed and empty body: bytes, headers, final sent observed
TLS backpressure: explicit cancel interrupted the response
TLS backpressure: owner WebSocket closure interrupted old transfer
TLS backpressure: pane run stop interrupted transfer and replacement run started
TLS backpressure: server stop returned and interrupted accepted transfer
terminal-file TLS process smoke passed
OpenSSH header wait: unverified cancel HTTP 503 result {'error': {'code': 'machine_unavailable'}} in 5.00s; GET not successful
OpenSSH header wait: owned target resumed and all processes drained
```

OpenSSHのヘッダー待ちは、所有するBプロセスだけをSIGSTOPし専用channel OPENを観測後、対象未確認のcancelを行った。Bで取消済みと推定せず、5秒で結果を確定できない503として返ることを記録した。finallyの最初にSIGCONTしA/B/SSHのdrainを確認。実OSファイルreadの長時間blockingとTLS停止を同時に発生させる試験は未実施。controlled workerのhold/実収束試験と上の実輸送停止は別の観測であり、同時再現を主張しない。

### browser fixtureの修正履歴

初回のlocal/SSH試験は、native downloadがpage/CDPのNetwork request一覧へ現れる前提、入力echoも含むmarkerの待機、printfのformat全体（clear/home付き）が複数引数で反復して先頭行を消すfixture、不適切なcat向けshell期待値、新WSのpane_ack/最新描画前の入力等で失敗した。製品を変更する前にブラウザーの保存実体、Download.url、実表示・frameとfixture scriptを直接確認した。native Downloadと保存SHAは成功しており、URLはDownload.url、未取得は隔離SSHの専用channel OPEN数を受動記録して確認する。

```text
TypeError: expect(received).toMatch(expected)
Matcher error: received value must be a string
Received has value: undefined

Locator: getByRole('dialog', { name: 'ファイルリンク' }).getByLabel('候補').locator('option').filter({ hasText: './notes.txt:4:2' })
Expected: 1
Received: 0
```

初回・診断rawを `t5-local-*.log` と `t5-ssh-terminal-file-links*.log` に残す。試験のassertを単に外さず、ブラウザーの一意の実出力・現在の入力所有・保存結果で待つようにした。並行runの証拠を消さないよう、Playwright出力先もlocal/SSH/holdで分離してignoreする。最終specには診断consoleや固定sleepを残さない。

### C2の実Chromium最終結果: pass

- `SODA_SERVER_BIN=<C2> pnpm --dir web exec playwright test --config playwright.file-links.config.ts` — **8 passed、50.7秒**（`t5-local-c2-complete.log`）。通常/専用窓、auto/local/remote、file/dir openerと実行拒否、Tab/Escape・背後PTYへの未送信、通常選択/修飾クリック/HTTP popup、空/HTML/256MiBのnative Download URL・名前・サイズ・分割SHA、URI-only dir、照合失敗/同名同sizeで全件コピー、引用とEnterなし、遅れたprepareの閉じる/paint失効、ホーム相対・diff・行列・OSC8・全角折返し、実権限chmod000除外/PJ外の可読file openを観測した。
- `SODA_SERVER_BIN=<C2> pnpm --dir web exec playwright test --config playwright.machine.config.ts --output test-results-file-links-ssh-c2 machine-terminal-file-links.spec.ts` — **6 passed、2.3分**（`t5-ssh-terminal-file-links-c2.log`）。実A/B・PTY・OpenSSHで同名異内容/B-onlyの保存とサイズ/SHA、prepareの実scope・物理headerとDownload.urlの一致、非対応capで専用channel0、選択切替/物理再接続/認証失効中の遅いprepareからGET再送0、SSH drop/FIFO/URI-only拒否、64MiB転送中の別target/WS取消拒否と元UIの取消・中断を確認した。
- `SODA_SERVER_BIN=<C2> pnpm --dir web exec playwright test terminal-dropped-file.spec.ts --grep '20 second hold' --output test-results-file-links-hold` — **1 passed**（`t5-local-c2-hold.log`）。同じ配布版で既存20秒保持の無貼付・入力解放を確認した。
- C2のブラウザー試験は計15件。C1や診断の成功、同ケースの反復・negative・smokeを加算しない。local初回C2は専用窓の初回描画/後続fitや、窓のfocusごとに予定される寸法変更の実frameより早く候補窓を開いて失敗した。実resize応答と各窓が発行した一意markerの可視反映を待ち、共有PTYの新paintでmodalを失効する製品の判定を緩めず最終8件を通した（`t5-local-c2-final.log`、`t5-local-c2-final-rerun.log`、`t5-local-c2-resize-*.log`も保存）。

### 受入判定と残る範囲

| 基準 | 判定 | 根拠 |
|---|---|---|
| AC1 | pass | native18unitとC2の絶対/相対/ホーム・diff/行列/OSC8/全角折返し、URL分離・不正URIのplain禁止 |
| AC2 | pass | 実TCP判定unit、C2の3設定・OS file/dir openと拒否、SSH同名異内容とブラウザー保存 |
| AC3 | pass | lookup/保持FD・owner/run/WS/物理gate、取消/最終flush・ownedIO52関連、C2 SSH/TLSの失効/停止、実256MiB・HTML非実行、実権限 |
| AC4 | pass | metadata全件/順序・曖昧組のcopy、URI-only dir、実PTYの引用/noEnter/FIFO、長い元パスnegative/positiveと20秒保持 |
| AC5 | pass | C2埋込asset一致、実Chromium/OpenSSH/PTY/opener・TLSと保存実体、利用手順と再実行入口 |
| AC-I1 | pass | 共有のファイルリンク入口、実modifier click/候補select/別確定、候補確認だけではactionなし |
| AC-I2 | pass | 旧callback negative、遅いprepare/閉じる・paint・機器/物理/認証切替で旧bind取消/GET0、同IDを再利用しない |
| AC-I3 | pass | Tab/Shift+Tab/Escapeと独立確定、専用窓、背後PTYへの操作キー漏れなし |
| AC-I4 | pass | 現在描画/操作revision・run/pinのunit、C2のpaintとSSH選択/物理失効、他窓のfocus維持 |
| AC-I5 | pass | 同じ20秒/8192B/FIFO・局所Client、実URI/copyと通常キー・Enterなし、copy救済しない入力上限回帰 |

異なる成功caseは **2405件**（Web722、server非ignored1415、関連Rust253、browser15）。同時に一回で全2405件greenだったという意味ではない。初回の4失敗、修正前の意図的negative、反復、process smokeはこの合計へ加算しない。15 ignoredの独立surfaceは上に保持する。

- この受入は通常認証済みLinux、同じOSユーザーの隔離A/B。SSHサーバー側fixtureはParamiko、clientは実システムOpenSSH。別OS/OSユーザー/実外部PC、WSL opener、Wayland/X11の全アプリ組合せは未検証。
- 実OS readの長時間blockingとTLS停止の同時再現は未実施。owned workerの実収束と実輸送停止は別々に観測した。
- local単体ではペイン選択切替中の遅延取消を独立には再現していない。同じClientの選択失効unit、local paint/閉じるとSSH先選択切替の実観測を組み合わせた根拠とし、全組合せの実機検証とはしない。
- 正式なOS別CPU/PSS/RSS/peakとidle/load比較は親の性能受入へ継承する。256MiB保存成功とソースの有界設計を正式なメモリー測定の代わりにしない。
- `./scripts/smoke --web-terminal-file-links` を将来の再受入入口として登録しshell構文check済み。既に実行済みの同一全体試験を重ねるためのfull smoke実行は行わない。test工程では次の固定commit・別worktreeによる限定起動smokeを実施する。

## 起動確認: 固定commitを別worktreeで実行

固定product commit **16f94f15**、detached worktree `/workspaces/sodashiitsu-rust-terminal-links-smoke-16f94f15`。そのcheckoutの追跡差分が空で、app.js SHA256 `941ae0f13e9f35b28af50cd67c09b4aed79895b99a7dbacfe11950d86c291edb`、app.css `9f7468a4c28a7cd714c83d5d3050e02c11ee5410d86cf4f574712cfb1323e095` がC2と一致した。同product source/assetの保存済みsoda（SHA 9dc4f40b…）とsodactlを使い、新しい全量targetは作っていない。node_modulesは既存依存へsymlinkし、依存installを反復しないため保存済みPlaywright CLIをNodeから実行した。

通常aidev smoke configをこの固定起動確認の2コマンドだけへ一時限定し、rootの `aidev smoke` がCLI経由で記録した。finallyで元bytesへ戻しcmp一致、復元SHAも記録。既に受入した全unit/E2Eを重ねず、権限とPJ外のlocal open、実SSHのB download/copyから最初に使える状態までを確認した。生出力 `t5-fixed-16f94f15-smoke.log`:

```text
smoke: 20261128-native-web-terminal-file-links
$ cd /workspaces/sodashiitsu-rust-terminal-links-smoke-16f94f15/web && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/terminal-files-16f94f15/soda node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config playwright.file-links.config.ts --grep 'unreadable files are excluded'

Running 1 test using 1 worker

(node:1850481) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)

[1/1] tests/terminal-file-links.spec.ts:120:1 › unreadable files are excluded while readable files outside the project can be opened
  1 passed (3.1s)
$ cd /workspaces/sodashiitsu-rust-terminal-links-smoke-16f94f15/web && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/terminal-files-16f94f15/soda node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config playwright.machine.config.ts --output test-results-file-links-smoke --grep 'SSH link downloads the selected B file'

Running 1 test using 1 worker

(node:1850686) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)

[1/1] tests/machine-terminal-file-links.spec.ts:58:1 › SSH link downloads the selected B file through the pinned channel, and drops copy into the B FIFO
  1 passed (22.4s)
smoke: pass (exit 0, 2 本)
restored smoke config sha256 28ea8ca899797706e3d54751da190982e4726b5a5f0fb28cf573011416fd8d0a
```

起動確認後もworktreeの追跡差分は空。この2件は2405の成功数へ重複加算しない。最終fresh reviewが残る。

## C3: 最終レビュー修正の負対照と復元

二点とも追加した回帰試験を残し、実際の製品ソースの修正条件だけを旧条件へ戻して失敗を確認した。Rustはlookup.rsを直接includeする既存release依存の小harnessであり、別の模擬ロジックではない。UID1000で実OS権限を使用し、ディレクトリmode000/0400/0100/0500を検査する。rootでもread_dirと子metadataによる実OS結果を比較し、黙って成功扱いのreturnは入れない。

### 数字のみの区切り付きパス

```text
$ vitest run tests/terminal-file-links.test.ts

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/terminal-file-links.test.ts (10 tests | 1 failed) 26ms
   × accepts numeric paths with separators but rejects bare numeric versions and words 6ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/terminal-file-links.test.ts > accepts numeric paths with separators but rejects bare numeric versions and words
AssertionError: expected [ 'version1.2.3', 'README.md' ] to deeply equal [ './123', '/123', '123/456', …(3) ]

- Expected
+ Received

  [
-   "./123",
-   "/123",
-   "123/456",
-   "123\\456",
    "version1.2.3",
    "README.md",
  ]

 ❯ tests/terminal-file-links.test.ts:27:68
     25| it('accepts numeric paths with separators but rejects bare numeric ver…
     26|   const s=snapshot([row('a',chars('./123 /123 123/456 123\\456 version…
     27|   expect(fileCandidates(s,0).candidates.map(v=>v.candidate.value)).toE…
       |                                                                    ^
     28| });
     29| it('maps native wide, combining and wrapped cells to exclusive buffer …

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 9 passed (10)
   Start at  17:48:01
   Duration  239ms (transform 64%, tests 20%, import 14%, worker 2%)

```

### ディレクトリのread/search

```text
$ t5-c3-rust-negative directory_requires_read_and_search_permission --nocapture

running 1 test

thread 'runtime::lookup::tests::directory_requires_read_and_search_permission' (1868903) panicked at /workspaces/sodashiitsu-rust/crates/server/src/runtime/terminal_files/lookup.rs:262:17:
assertion `left == right` failed: mode 0
  left: true
 right: false
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::lookup::tests::directory_requires_read_and_search_permission ... FAILED

failures:

failures:
    runtime::lookup::tests::directory_requires_read_and_search_permission

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s

```

それぞれ固定ソースへ復元後cmp exit0。Rust正対照harness6件成功、Web全unit53ファイル723件成功。rawは `t5-c3-rust-{negative,positive,cmp}.log` と `t5-c3-ui-{negative,cmp,unit,build}.log`。Web build（vue-tsc・vite・display asset生成）成功。app.js SHA256 `51b7fce06c5456bbd2cd8deea66b0de91389c8c194ceadadeceed6b9f1ca4468`。同じ名前を使った初回scratchログは担当間で衝突したため正式根拠にせず、担当名を付けて負対照・復元を取り直した。C3の実配布起動・ブラウザー検証はこの後に行う。

C3の保存済みrelease server test binaryでは単数 `terminal_file` フィルター38件成功（C2の36件に新規回帰2件）。A relay7件、locality1件も成功。同じ試験の複数フィルター・小harnessの成功は重複加算しない。raw `t5-c3-rust-terminal-file.log`、`t5-c3-rust-relay.log`、`t5-c3-rust-locality.log`。Rust担当が禁止されている `cargo fmt --all -- --check` を誤実行したがcheckのみで所有外の変更なしをrootも確認した。以後は既定 `cargo fmt -- --check` か所有ファイルのrustfmtだけを使う。配布buildは進行中。

## C3配布試験のテスト側是正

localは7 pass/1 fail。権限拒否の通知が通知欄とエラー欄の二箇所に出るため、追加specのgetByTextがstrict violationになった。固定71b0cc48のsmokeも同じ失敗（数値パスのケースは成功）。製品の拒否条件を弱めず、エラー欄のp[role=alert]だけを観測するspecへ是正する。配布binary/asset/製品sourceは不変。rawを残してtestからcodingへ戻す。

```text
smoke: 20261128-native-web-terminal-file-links
$ cd /workspaces/sodashiitsu-rust-terminal-links-smoke-71b0cc48/web && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/terminal-files-71b0cc48/soda node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config playwright.file-links.config.ts --grep 'visible relative|unreadable files are excluded'

Running 2 tests using 1 worker

(node:1890225) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/terminal-file-links.spec.ts:80:1 › visible relative, diff, positioned, OSC 8 and wide wrapped paths resolve without treating an HTTP URL as a file
[2/2] tests/terminal-file-links.spec.ts:120:1 › unreadable files are excluded while readable files outside the project can be opened
  1) tests/terminal-file-links.spec.ts:120:1 › unreadable files are excluded while readable files outside the project can be opened 

    Error: expect(locator).toBeVisible() failed

    Locator: getByText('保存先を確認できなかったため、端末に貼り付けられませんでした。')
    Expected: visible
    Error: strict mode violation: getByText('保存先を確認できなかったため、端末に貼り付けられませんでした。') resolved to 2 elements:
        1) <span data-v-2003f5fa="">…</span> aka getByRole('alert').getByText('保存先を確認できなかったため、端末に貼り付けられませんでした。')
        2) <p role="alert" class="error" data-v-2003f5fa="">保存先を確認できなかったため、端末に貼り付けられませんでした。</p> aka locator('p').filter({ hasText: '保存先を確認できなかったため、端末に貼り付けられませんでした。' })

    Call log:
      - Expect "toBeVisible" getByText('保存先を確認できなかったため、端末に貼り付けられませんでした。') with timeout 12000ms
      - waiting for getByText('保存先を確認できなかったため、端末に貼り付けられませんでした。')


      126 |  const dialog=await showLinks(page),select=dialog.getByLabel('候補');await expect(select.locator('option',{hasText:allowed})).toHaveCount(1);await expect(select.locator('option',{hasText:denied})).toHaveCount(0);await expect(select.locator('option',{hasText:deniedDir})).toHaveCount(0);expect(actions).toBe(0);expect(downloads).toBe(0);expect(await readFile(log,'utf8').catch(()=>'' )).toBe('');
      127 |  await selectLink(dialog,allowed);await dialog.getByRole('button',{name:'開く',exact:true}).click();await expect.poll(async()=>await readFile(log,'utf8').catch(()=>'' )).toBe(allowed+'\n');expect(downloads).toBe(0);await dialog.getByRole('button',{name:'閉じる'}).click();
    > 128 |  const wire=frames(page),before=wire.bytes().length;await uriDrop(activePane(page).locator('.terminal-host'),[pathToFileURL(deniedDir).href]);await expect(page.getByText('保存先を確認できなかったため、端末に貼り付けられませんでした。')).toBeVisible();expect(wire.bytes().length).toBe(before);
          |                                                                                                                                                                                                               ^
      129 | });
      130 |
        at /workspaces/sodashiitsu-rust-terminal-links-smoke-71b0cc48/web/tests/terminal-file-links.spec.ts:128:207

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results-file-links-local/terminal-file-links-unread-f24cf-e-the-project-can-be-opened/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results-file-links-local/terminal-file-links-unread-f24cf-e-the-project-can-be-opened/error-context.md


  1 failed
    tests/terminal-file-links.spec.ts:120:1 › unreadable files are excluded while readable files outside the project can be opened 
  1 passed (7.5s)
smoke: fail (exit 1, 2 本)
```

最初の起動コマンドにもrootの設定記述ミスがあり、CLIが引用符ごと実行してexit127となった。この時点では製品は起動していない。設定をCLIの既存形式へ直し、原本へ復元cmp済み。raw:

```text
smoke: 20261128-native-web-terminal-file-links
$ "cd /workspaces/sodashiitsu-rust-terminal-links-smoke-71b0cc48/web && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/terminal-files-71b0cc48/soda node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config playwright.file-links.config.ts --grep 'visible relative|unreadable files are excluded'"
sh: 1: cd /workspaces/sodashiitsu-rust-terminal-links-smoke-71b0cc48/web && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/terminal-files-71b0cc48/soda node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config playwright.file-links.config.ts --grep 'visible relative|unreadable files are excluded': not found
smoke: fail (exit 127, 2 本)
```

通知欄の可視alert内spanを対象とした最終specで権限ケース1件成功（3.6秒）。先の7件と合わせlocal8件成功。20秒保持の既存1件も正規playwright.config.tsで成功。文言・可視性・未入力の観測は保っている。非表示のp欄を選んだ中間の試験失敗と誤configでのNo tests foundも成功に数えない。製品source/asset/binaryは71b0cc48と同じ。

raw `t5-c3-ui-permissions.log`:

```text

Running 1 test using 1 worker

(node:1890766) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/terminal-file-links.spec.ts:120:1 › unreadable files are excluded while readable files outside the project can be opened
  1) tests/terminal-file-links.spec.ts:120:1 › unreadable files are excluded while readable files outside the project can be opened 

    Error: expect(locator).toBeVisible() failed

    Locator:  locator('p[role=alert]').getByText('保存先を確認できなかったため、端末に貼り付けられませんでした。')
    Expected: visible
    Received: hidden
    Timeout:  12000ms

    Call log:
      - Expect "toBeVisible" locator('p[role=alert]').getByText('保存先を確認できなかったため、端末に貼り付けられませんでした。') with timeout 12000ms
      - waiting for locator('p[role=alert]').getByText('保存先を確認できなかったため、端末に貼り付けられませんでした。')
        28 × locator resolved to <p role="alert" class="error" data-v-2003f5fa="">保存先を確認できなかったため、端末に貼り付けられませんでした。</p>
           - unexpected value "hidden"


      126 |  const dialog=await showLinks(page),select=dialog.getByLabel('候補');await expect(select.locator('option',{hasText:allowed})).toHaveCount(1);await expect(select.locator('option',{hasText:denied})).toHaveCount(0);await expect(select.locator('option',{hasText:deniedDir})).toHaveCount(0);expect(actions).toBe(0);expect(downloads).toBe(0);expect(await readFile(log,'utf8').catch(()=>'' )).toBe('');
      127 |  await selectLink(dialog,allowed);await dialog.getByRole('button',{name:'開く',exact:true}).click();await expect.poll(async()=>await readFile(log,'utf8').catch(()=>'' )).toBe(allowed+'\n');expect(downloads).toBe(0);await dialog.getByRole('button',{name:'閉じる'}).click();
    > 128 |  const wire=frames(page),before=wire.bytes().length;await uriDrop(activePane(page).locator('.terminal-host'),[pathToFileURL(deniedDir).href]);await expect(page.locator('p[role=alert]').getByText('保存先を確認できなかったため、端末に貼り付けられませんでした。')).toBeVisible();expect(wire.bytes().length).toBe(before);
          |                                                                                                                                                                                                                                        ^
      129 | });
      130 |
        at /workspaces/sodashiitsu-rust/web/tests/terminal-file-links.spec.ts:128:232

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results-file-links-local/terminal-file-links-unread-f24cf-e-the-project-can-be-opened/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results-file-links-local/terminal-file-links-unread-f24cf-e-the-project-can-be-opened/error-context.md


  1 failed
    tests/terminal-file-links.spec.ts:120:1 › unreadable files are excluded while readable files outside the project can be opened 
```

raw `t5-c3-ui-hold.log`:

```text
Error: No tests found

```

raw `t5-c3-ui-permissions2.log`:

```text

Running 1 test using 1 worker

(node:1892753) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/terminal-file-links.spec.ts:120:1 › unreadable files are excluded while readable files outside the project can be opened
  1 passed (3.6s)
```

raw `t5-c3-ui-hold2.log`:

```text

Running 1 test using 1 worker

(node:1893034) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/terminal-dropped-file.spec.ts:265:1 › the 20 second hold discards every path and releases keys to the same run
  1 passed (23.7s)
```


## C3最終受入（a0548e45固定、製品71b0cc48）

- Web全unit 723件・build/typecheck成功。release server同じ保存binaryのterminal_file38件とrelay7件ほか関連範囲成功。以前に確認した無関係の全server/coreを重ねて流していない。C2の集計2405に新unit3件を加え、重複を除く累積成功は2408件。内訳Web723・server1417・core253・ブラウザー15。serverの15 ignoredと実OS blocking syscall等の未検証条件はC2記録どおり保持し、全数一括greenとは主張しない。
- C3実Chromiumのlocal8件（初回7件成功＋是正した通知ケース1件成功）、既存hold1件、SSH6件成功。数字だけの ./123 の現在cwdでの選択、mode000 directoryの候補除外とURI-only dropの通知・入力0を追加確認。SSH同名別内容、旧physical/auth/run、実ブラウザー保存と取消も同じ配布物で成功。
- C3 release soda SHA256 `3729f6c3b8423932e624461cd7df6b67e2724e27bc66499ba4ac6d5e948634aa`、sodactl `fb0ad03373351adb65859a8ea1ad770ae52f241720333d42ffb79f2b706df1da`、保存server-test `1d8100158d96fab12efb2830d0d694b5c59c58bb461207bc430f0dbefae817ba`。保存先 `t5-c3-rust-{soda,sodactl,server-test}` と `terminal-files-71b0cc48/`。実配信app.jsはharnessが現在distとのbyte一致を検査し、固定worktreeのapp.js SHA `51b7fce06c5456bbd2cd8deea66b0de91389c8c194ceadadeceed6b9f1ca4468` も一致。
- AC1/AC3/AC4はD26の二修正と新しい実観測でpass、他のAC2/AC5・AC-I1〜5は同じC3配布経路のlocal/SSH/holdとTLS結果でpass。設計・tasksの被覆は10/10、gap0。最終独立再レビューは次工程。

### TLSとOpenSSHの実プロセス確認

```text
TLS fixed and empty body: bytes, headers, final sent observed
TLS backpressure: explicit cancel interrupted the response
TLS backpressure: owner WebSocket closure interrupted old transfer
TLS backpressure: pane run stop interrupted transfer and replacement run started
TLS backpressure: server stop returned and interrupted accepted transfer
terminal-file TLS process smoke passed
OpenSSH header wait: unverified cancel HTTP 503 result {'error': {'code': 'machine_unavailable'}} in 5.00s; GET not successful
OpenSSH header wait: owned target resumed and all processes drained
```

### 固定コミット別worktreeのaidev smoke

```text
smoke: 20261128-native-web-terminal-file-links
$ cd /workspaces/sodashiitsu-rust-terminal-links-smoke-a0548e45/web && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/terminal-files-71b0cc48/soda node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config playwright.file-links.config.ts --grep 'visible relative|unreadable files are excluded'

Running 2 tests using 1 worker

(node:1896567) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/terminal-file-links.spec.ts:80:1 › visible relative, diff, positioned, OSC 8 and wide wrapped paths resolve without treating an HTTP URL as a file
[2/2] tests/terminal-file-links.spec.ts:120:1 › unreadable files are excluded while readable files outside the project can be opened
  2 passed (6.0s)
$ cd /workspaces/sodashiitsu-rust-terminal-links-smoke-a0548e45/web && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/terminal-files-71b0cc48/soda node /workspaces/sodashiitsu-rust/web/node_modules/@playwright/test/cli.js test --config playwright.machine.config.ts machine-terminal-file-links.spec.ts --output test-results-file-links-c3-smoke --grep 'SSH link downloads the selected B file'

Running 1 test using 1 worker

(node:1896952) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/machine-terminal-file-links.spec.ts:58:1 › SSH link downloads the selected B file through the pinned channel, and drops copy into the B FIFO
  1 passed (23.3s)
smoke: pass (exit 0, 2 本)
```

固定worktree `/workspaces/sodashiitsu-rust-terminal-links-smoke-a0548e45` のHEADはa0548e4503ba0c55e1897c31c007de61ad3af144。前後とも追跡ファイル差分なし。node_modulesは元作業場への検証用symlink。root aidev smokeは2コマンド・local2/SSH1件成功。root configは実行後cmp一致、SHA `28ea8ca899797706e3d54751da190982e4726b5a5f0fb28cf573011416fd8d0a` に復元。生出力の行末空白はそのまま保持するためdiff --checkの文書警告になるが、製品コードの空白エラーはない。
