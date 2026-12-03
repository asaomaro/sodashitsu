# 検証記録：表示面の配置と再利用（実装中）

## T1 固定候補v1

実装担当のSTOP後にrootが整形し、Rust/Cargo・SDK・Vueと試験用scriptsを含む1705入力のbytes/SHA/modeを固定。manifest `source-freeze-t1-v1.json` SHA `621791b0714a6ad8da6ef04420e950e18454ecf18e7173489e7835f7f5a529c1`。実行後も一致を確認した。

- `cargo test --release --locked -p sodashitsu-display`: 39 passed、0 failed、0 ignored。4・6・13・13件のテストと3件のdoctestの合計。意図したcompile_fail doctestを実ビルド負対照の成功と混同しない。
- `pnpm exec vitest run tests/displays.test.ts`: 51 passed、0 failed。
- `pnpm exec vue-tsc --noEmit`: exit0。
- 独立taskcheck T1 R1: `CHECK: ok / FINDINGS: 0`。共有検査・CLI・有界な発行順と回収・管理配列・decoderを読解した。実行はrootが担当。

サーバーのdisplay関連とCLI、タスク全体の完了確認はこの時点では未完了。T2以降の配置・保存・実ブラウザー/GTK-Wryを受入済みとは扱わない。

この候補の上記実行では失敗は発生していない。rawログは `.git/aidev-notification-fixtures/display-layout-primary/` に保持する。

### T1 サーバー初回実行の失敗

`cargo test --release --locked -p sodashitsu-server --lib display` は実ビルド0（7m50s）の後、69 passed / 2 failed / 0 ignored、exit101。追加したペイン要求の正例の形式と、既存の保存再起動のStateInUseを切り分ける。この結果を成功や負対照として数えない。

```text
---- runtime::displays::settings::tests::current_saved_policy_and_version_survive_normal_restart_and_noop_preserves_bytes_and_mode stdout ----

thread 'runtime::displays::settings::tests::current_saved_policy_and_version_survive_normal_restart_and_noop_preserves_bytes_and_mode' (1417709) panicked at crates/server/src/runtime/displays/settings/tests.rs:201:53:
called `Result::unwrap()` on an `Err` value: StateInUse

---- runtime::pane_invocation::display::tests::pane_socket_set_shares_strict_placement_validation stdout ----

thread 'runtime::pane_invocation::display::tests::pane_socket_set_shares_strict_placement_validation' (1418001) panicked at crates/server/src/runtime/pane_invocation/display.rs:224:76:
called `Result::unwrap()` on an `Err` value: InvalidRequest


failures:
    runtime::displays::settings::tests::current_saved_policy_and_version_survive_normal_restart_and_noop_preserves_bytes_and_mode
    runtime::pane_invocation::display::tests::pane_socket_set_shares_strict_placement_validation

test result: FAILED. 69 passed; 2 failed; 0 ignored; 0 measured; 1410 filtered out; finished in 7.72s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

同じ保存済み候補の実行ファイル（SHA `3e638b84b3d0bf980160308934f3f0986d7eff4dbfcee331c4155644bf852156`）で保存再起動テスト1件を単独実行するとexit0。テストソースは保存してあった原版のSHAとも一致した。ただし並列初回のStateInUseの原因は断定せず、修正後候補の関連範囲でも結果を確認する。

```text
running 1 test
test runtime::displays::settings::tests::current_saved_policy_and_version_survive_normal_restart_and_noop_preserves_bytes_and_mode ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1480 filtered out; finished in 0.21s
```

新規pane正例の失敗は、実parserが要求するNDJSON末尾のLFをテストが付けていなかったためだった。否定例にも同じ不足があり、kind検証へ届く前の拒否になっていた。製品の受理条件は緩めず、試験入力を実フレーミングに合わせて修正する。

## T1 LF修正後候補v2（再検証中）

正例・負例を共通のLFフレーミングへ修正した。v1から変更された検証入力は `crates/server/src/runtime/pane_invocation/display.rs` の新規テストだけ。rootのfmtとdiff-checkはexit0。1705入力の新manifest `source-freeze-t1-v2.json` SHA `5a4e269fbfe94914dbc8d7c4125181b97aba8a7c005033c86720d4fbee463264` を保存し、一致を再確認した。

v1のCLI `cargo test --release --locked -p sodactl placement_tests` は1 passed/0 failed、exit0。共有モデル39件、Vue decoder51件、型検査とCLIのソース・依存入力に変更がないため結果を再利用する。サーバーは同じdisplay関連範囲を並列数変更なしで再実行中。独立taskcheck T1 R2はLF修正をfocused再点検し指摘0。

### T1 最終結果

同一の `cargo test --release --locked -p sodashitsu-server --lib display`（並列数変更なし）は実ビルド0、71 passed / 0 failed / 0 ignored、exit0。初回のStateInUseは単独およびこの関連範囲の再実行で発生しなかったが、原因は未特定として初回ログを保持した。最終test binaryを保存（SHA `0292f4659c5434ab16f617469a7a23dcf592d9a9635336c4bea5bfb118958349`）。全1705入力のbytes/mode/SHAが候補v2と一致し、fmt-check・diff-checkもexit0。

T1の異なる検査は162件成功（共有39・Vue51・CLI1・サーバー71）。型検査・独立R1/R2は成功。失敗後の再実行を成功件数に重複加算していない。新規契約の機能検査であり、初回失敗を負対照と扱っていない。各rawログのSHAと候補は [T1 evidence](evidence/t1-validation.json) に記録。T2以降とwork全体の受入は継続中。
