# 検証記録 — 担当MCPの版付き編集

## T1 負例

公開ガードを編集に適用する前の実装では、新規の公開競合試験4件が失敗した。復元後に cmp で一致を確認した。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 58.53s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/693ceeb5c4ef5d85/out/sodashitsu_server-693ceeb5c4ef5d85)

running 4 tests
test runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_suppresses_read_after_held_login_revocation ... FAILED
test runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_suppresses_status_after_held_login_revocation ... FAILED
test runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_closes_partial_save_after_held_login_revocation ... FAILED
test runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_reports_unknown_save_after_held_login_revocation ... FAILED

failures:

---- runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_suppresses_read_after_held_login_revocation stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_suppresses_read_after_held_login_revocation' (2193173) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:124:35:
project response reached the pane before revocation: (Running(Target { pane_id: f320c80c-1d2b-444f-a9a6-0870e144e9be, run_id: 3bd6d287-394d-4aa2-bc27-4b273b2bfcd4 }), [123, 34, 114, 101, 115, 117, 108, 116, 34, 58, 123, 34, 100, 111, 99, 117, 109, 101, 110, 116, 95, 105, 100, 34, 58, 34, 102, 52, 98, 101, 54, 53, 53, 49, 45, 55, 52, 52, 98, 45, 52, 97, 57, 97, 45, 97, 50, 100, 97, 45, 50, 51, 56, 101, 51, 55, 97, 52, 100, 49, 100, 51, 34, 44, 34, 102, 105, 108, 101, 95, 118, 101, 114, 115, 105, 111, 110, 34, 58, 34, 57, 50, 52, 50, 50, 54, 99, 49, 99, 53, 55, 50, 97, 102, 101, 57, 51, 98, 57, 50, 100, 50, 100, 55, 50, 51, 48, 99, 97, 100, 99, 54, 98, 48, 51, 49, 100, 52, 50, 99, 51, 55, 50, 56, 55, 98, 48, 98, 53, 54, 48, 57, 97, 55, 53, 97, 48, 54, 99, 57, 99, 101, 53, 54, 34, 44, 34, 112, 97, 116, 104, 34, 58, 34, 116, 97, 115, 107, 46, 109, 100, 34, 44, 34, 116, 101, 120, 116, 34, 58, 34, 66, 45, 111, 110, 108, 121, 32, 101, 100, 105, 116, 97, 98, 108, 101, 32, 116, 101, 120, 116, 34, 125, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 49, 125, 10])
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_suppresses_status_after_held_login_revocation stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_suppresses_status_after_held_login_revocation' (2193174) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:124:35:
project response reached the pane before revocation: (Running(Target { pane_id: 4060f5ab-3604-4ca2-8828-e04a6305bd41, run_id: 26788721-7f21-4c17-9e2b-451968e985d1 }), [123, 34, 114, 101, 115, 117, 108, 116, 34, 58, 123, 34, 99, 108, 101, 97, 110, 117, 112, 95, 105, 110, 99, 111, 109, 112, 108, 101, 116, 101, 34, 58, 102, 97, 108, 115, 101, 44, 34, 100, 111, 99, 117, 109, 101, 110, 116, 95, 105, 100, 34, 58, 34, 54, 56, 54, 99, 49, 55, 57, 53, 45, 100, 50, 98, 49, 45, 52, 102, 52, 55, 45, 97, 51, 54, 101, 45, 51, 100, 102, 101, 56, 54, 57, 100, 102, 57, 56, 57, 34, 44, 34, 101, 102, 102, 101, 99, 116, 34, 58, 34, 110, 111, 110, 101, 34, 44, 34, 101, 114, 114, 111, 114, 34, 58, 110, 117, 108, 108, 44, 34, 112, 97, 116, 104, 34, 58, 34, 116, 97, 115, 107, 46, 109, 100, 34, 44, 34, 115, 116, 97, 116, 101, 34, 58, 34, 105, 100, 108, 101, 34, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 110, 117, 108, 108, 125, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 49, 125, 10])

---- runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_closes_partial_save_after_held_login_revocation stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_closes_partial_save_after_held_login_revocation' (2193171) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:124:35:
project response reached the pane before revocation: (Running(Target { pane_id: 4905b754-f8e2-4598-b7e4-1fd1c51cf000, run_id: 3c423f4a-6bd0-45be-98c8-060a235748e1 }), [123, 34, 114, 101, 115, 117, 108, 116, 34, 58, 123, 34, 99, 108, 101, 97, 110, 117, 112, 95, 105, 110, 99, 111, 109, 112, 108, 101, 116, 101, 34, 58, 102, 97, 108, 115, 101, 44, 34, 100, 111, 99, 117, 109, 101, 110, 116, 95, 105, 100, 34, 58, 34, 48, 102, 102, 48, 52, 57, 53, 101, 45, 48, 52, 56, 55, 45, 52, 49, 57, 102, 45, 56, 54, 97, 50, 45, 102, 50, 102, 56, 101, 49, 100, 51, 50, 102, 55, 50, 34, 44, 34, 101, 102, 102, 101, 99, 116, 34, 58, 34, 110, 111, 110, 101, 34, 44, 34, 101, 114, 114, 111, 114, 34, 58, 110, 117, 108, 108, 44, 34, 112, 97, 116, 104, 34, 58, 34, 116, 97, 115, 107, 46, 109, 100, 34, 44, 34, 115, 116, 97, 116, 101, 34, 58, 34, 113, 117, 101, 117, 101, 100, 34, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 110, 117, 108, 108, 125, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 49, 125, 10])

---- runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_reports_unknown_save_after_held_login_revocation stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_reports_unknown_save_after_held_login_revocation' (2193172) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:124:35:
project response reached the pane before revocation: (Running(Target { pane_id: 43bc127f-cf10-432e-b048-c7c6fe29106e, run_id: 658f643b-e362-4e41-9dd5-d7417b156397 }), [123, 34, 114, 101, 115, 117, 108, 116, 34, 58, 123, 34, 99, 108, 101, 97, 110, 117, 112, 95, 105, 110, 99, 111, 109, 112, 108, 101, 116, 101, 34, 58, 102, 97, 108, 115, 101, 44, 34, 100, 111, 99, 117, 109, 101, 110, 116, 95, 105, 100, 34, 58, 34, 52, 48, 97, 48, 51, 48, 55, 102, 45, 52, 54, 57, 98, 45, 52, 55, 52, 97, 45, 57, 98, 49, 55, 45, 98, 99, 98, 100, 101, 49, 100, 102, 54, 97, 49, 52, 34, 44, 34, 101, 102, 102, 101, 99, 116, 34, 58, 34, 110, 111, 110, 101, 34, 44, 34, 101, 114, 114, 111, 114, 34, 58, 110, 117, 108, 108, 44, 34, 112, 97, 116, 104, 34, 58, 34, 116, 97, 115, 107, 46, 109, 100, 34, 44, 34, 115, 116, 97, 116, 101, 34, 58, 34, 113, 117, 101, 117, 101, 100, 34, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 110, 117, 108, 108, 125, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 49, 125, 10])


failures:
    runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_closes_partial_save_after_held_login_revocation
    runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_reports_unknown_save_after_held_login_revocation
    runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_suppresses_read_after_held_login_revocation
    runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_suppresses_status_after_held_login_revocation

test result: FAILED. 0 passed; 4 failed; 0 ignored; 0 measured; 847 filtered out; finished in 0.27s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

保存がBに未送信という出所だけを落とすと、未送信試験が結果不明を受け取って失敗した。復元後に cmp で一致を確認した。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: variant `UnsentSave` is never constructed
   --> crates/server/src/runtime/pane_invocation/project_read.rs:256:5
    |
255 | enum ExchangeFailure {
    |      --------------- variant in this enum
256 |     UnsentSave(Failure),
    |     ^^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 54.37s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/693ceeb5c4ef5d85/out/sodashitsu_server-693ceeb5c4ef5d85)

running 1 test
test runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_retains_known_unsent_save_after_held_login_revocation ... FAILED

failures:

---- runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_retains_known_unsent_save_after_held_login_revocation stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_retains_known_unsent_save_after_held_login_revocation' (2200205) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_edit_publication.rs:119:9:
assertion `left == right` failed
  left: Some(Rejected(OutcomeUnknown))
 right: Some(Rejected(Unauthorized))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::scope::tests::machine_launch::operator_edit_publication::edit_publication_retains_known_unsent_save_after_held_login_revocation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 851 filtered out; finished in 0.10s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T1 正例

編集・観測・実行を含む machine_launch の24件が成功した。実 sodactl が必要な既存2件は別の配布ビルドで実行する。

## T2 MCPの単体試験

MCPの14試験が成功。512 KiBの全バイトがエスケープされる値を既存のペイン型とMCPの両方で往復させ、128 KiBの他操作と通知の境界も確認した。旧入力フレーム上限で最大値の試験が失敗し、ソースを復元して cmp で確認した。

```text
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.84s
     Running unittests src/main.rs (target/debug/build/sodactl/db36430f9b56021c/out/sodactl-db36430f9b56021c)

running 1 test
test work_mcp::tests::edit::escaped_edit_text_round_trips_in_a_single_response ... FAILED

failures:

---- work_mcp::tests::edit::escaped_edit_text_round_trips_in_a_single_response stdout ----

thread 'work_mcp::tests::edit::escaped_edit_text_round_trips_in_a_single_response' (2204538) panicked at crates/sodactl/src/work_mcp/tests/edit.rs:65:5:
assertion `left == right` failed
  left: [Save, Read, Status]
 right: [Save, Save, Read, Status]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    work_mcp::tests::edit::escaped_edit_text_round_trips_in_a_single_response

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 44 filtered out; finished in 0.26s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

## T3 開発ビルド

本物の sodactl stdioで、応答前の認可失効・部分応答、Bの確定後にだけ保存応答を止める試験、同じ票の照会、再送の検知器、CLIとの保存枠競合、管理用ファイルの拒否を含む2件が通過。両SDKのOpenSSH結合で4実PTYが全バイトエスケープの524288バイトを保存して読み直した。1バイト超過、版違い、別担当、通常、旧実PTY経路を拒否し、Aのルート・実cwdとBの固定外への副作用がなかった。開発ビルドでは実SSH待機が8秒を超えたため、外部治具の待機を35秒に伸ばし、各交換の製品期限を保った。

## 配布用の外部検証

コミット 87b646359bb2936c718c67bb0e7e43a8ed7561bc から私用のHOMEとTMPDIRを分離した外部worktreeでreleaseを作った。Rust120件、Node.js SDK14件、実OpenSSH3シナリオと実Codex・Claude Codeのツール検出が通過した。外部worktreeの追跡対象に変更はなく、aidevのsmoke設定52件も実行前のSHA-256に戻った。 [生ログ](external-machine-operator-project-edit-mcp-r1.log) [実行証跡](external-machine-operator-project-edit-mcp-r1.json)

| 条件 | 観測結果 |
| --- | --- |
| AC1 | 固定Bの512 KiBの本文を保存・再読取りし、版と編集票の成功結果をCLIと照合。管理用の読取りは票がnullで、保存は拒否。 |
| AC2 | 失効した読取り・照会をstale_paneに、Bで受付済みの保存の公開競合をoutcome_unknownに分類。部分応答は追記せず閉じ、実stdioが元IDでBのデータを含まない失敗を返した。物理送信前の失効とBが実際に保存した後も別々に確認。 |
| AC3 | 512 KiB全バイトがエスケープされた要求と応答を両層で往復し、1バイト超過の前後で版が変わらず、非保存は128 KiBを超えると実行されなかった。応答だけの喪失後、現在の担当で同じ票を照会してsavedを得た。再送検知器には次のSaveが到達せず、Bの効果は一回。 |
| AC4 | Rust・Node.jsの4実PTYとOpenSSHで、固定B、Aのルートと実cwd、通常・別担当・切断後の同じ実PTYを照合。実CLIがBの書き込み枠を保留した間にMCPの保存がbusyとなり、確定した本文は一件、競合した票はidleのまま。 |

## 最終R1差し戻しの検証

空白の無視を従来の境界に戻し、128 KiBと1バイト超過のCRLF、最大フレーム超過、直後の正常なフレームを実リーダーで検証した。従来の誤った空白境界へ戻すと次の負例が再現し、修正に復元後cmpで確認した。

```text
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 4.42s
     Running unittests src/main.rs (target/debug/build/sodactl/db36430f9b56021c/out/sodactl-db36430f9b56021c)

running 1 test
test work_mcp::tests::malformed_frames_are_bounded_and_cannot_turn_into_requests ... FAILED

failures:

---- work_mcp::tests::malformed_frames_are_bounded_and_cannot_turn_into_requests stdout ----

thread 'work_mcp::tests::malformed_frames_are_bounded_and_cannot_turn_into_requests' (2274978) panicked at crates/sodactl/src/work_mcp/tests.rs:144:5:
assertion `left == right` failed
  left: 6
 right: 7
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    work_mcp::tests::malformed_frames_are_bounded_and_cannot_turn_into_requests

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 44 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

開発ビルドで共通リーダー5件、MCP14件、実stdio4件に成功。実stdioではログアウトのほか、B側回線の物理回収とAのrun停止が、公開前・一部公開後の読取り/保存を止めることを確認した。試験は確定したBの本文を観測してから認可を失わせた。

配布用コミット 96fee6943f590c110e6fc566d041cfcea00c0f71 で再実行し、Rust125件、Node.js SDK14件、実OpenSSH3シナリオ、実CodexとClaude Codeの検出2件がすべて通過した。配布用の外部worktreeの追跡対象は変更されず、smoke設定を元のSHA-256に復元した。 [生ログ](external-machine-operator-project-edit-mcp-r2.log) [実行証跡](external-machine-operator-project-edit-mcp-r2.json)

    smoke: pass (exit 0, 2 本)

## 最終R2差し戻しの検証

改行を待たずEOFとなった128 KiB超の入力をエラーにする。128 KiBと末尾CRでは無応答、1バイト超過では単一のフレームエラー、絶対上限超過では二重応答なし。上限内の全サイズ保存もLFがなければ交換を開始しない。開発ビルドで共通リーダー5件とMCP15件を確認した。修正のEOF条件を削ると次の負例が失敗し、初期の修正を復元してcmpした。

```text
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 4.44s
     Running unittests src/main.rs (target/debug/build/sodactl/db36430f9b56021c/out/sodactl-db36430f9b56021c)

running 1 test
test work_mcp::tests::oversized_unterminated_frames_report_once_without_dispatching ... FAILED

failures:

---- work_mcp::tests::oversized_unterminated_frames_report_once_without_dispatching stdout ----

thread 'work_mcp::tests::oversized_unterminated_frames_report_once_without_dispatching' (2306647) panicked at crates/sodactl/src/work_mcp/tests.rs:179:9:
assertion `left == right` failed
  left: 1
 right: 2
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    work_mcp::tests::oversized_unterminated_frames_report_once_without_dispatching

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 45 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

修正コミット 68965efc18834d2a617963cba6c66a1eb2adba2d の配布用 sodactl と共通リーダーで、Rust20件、STDIO実プロセス6ケースの差分確認が通過した。長い保存をEOFで閉じた場合はフレームエラー一件、LFで閉じた場合は元ID付きのペイン環境エラーになり、未完の保存要求を交換に渡さないことを確認した。実SSHとBの保存経路の検証は、今回の差分が呼び出していない直前のR2で記録した。 [生ログ](external-machine-operator-project-edit-mcp-r3.log) [実行証跡](external-machine-operator-project-edit-mcp-r3.json)

    smoke: pass (exit 0)
