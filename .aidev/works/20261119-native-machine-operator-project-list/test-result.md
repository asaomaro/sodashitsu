# 検証 — 接続先ディレクトリ一覧

## 固定したルートの一覧

workspace-filesの28件が通過した。通常の一覧と同じ並び、種類、除外を使用し、見つからない子と別の物理ルートを区別した。途中の置換を記憶する判定を外すと、途中で差し替えた後に名前と実体を戻したルートから部分的な一覧を返した。

```text
running 1 test

thread 'tokio-rt-worker' (2277105) panicked at crates/workspace-files/src/fs/tests.rs:553:27:
called `Result::unwrap_err()` on an `Ok` value: ListReply { path: RelativePath { bytes: 0 }, entries: [Entry { name: Name { bytes: 1 }, kind: File }], limited: false, skipped: 1 }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'fs::tests::scoped_list_rejects_a_root_replacement_observed_during_enumeration' (2277104) panicked at crates/workspace-files/src/fs/tests.rs:558:6:
called `Result::unwrap()` on an `Err` value: Internal
test fs::tests::scoped_list_rejects_a_root_replacement_observed_during_enumeration ... FAILED

failures:

failures:
    fs::tests::scoped_list_rejects_a_root_replacement_observed_during_enumeration

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 27 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-workspace-files --lib`
```

## 接続先Bの専用経路

通信の2件と、Bの本文読み取りを含む対象5件が通過した。2000件・合計128 KiBの引用符入りの名前を正規の一覧として送受信し、別Actor・run・引受を拒否した。一覧取得後の物理PJ差し替えでは結果を捨て、元のPJを戻しても古い資格を使えない。受け取った応答の識別子照合を外すと、別workspaceの応答を受け入れた。

```text
running 1 test

thread 'machine_operator::project_list::tests::project_list_rejects_wrong_scope_position_and_non_listing_values' (2289582) panicked at crates/tasks/src/machine_operator/project_list.rs:262:13:
workspace_id
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test machine_operator::project_list::tests::project_list_rejects_wrong_scope_position_and_non_listing_values ... FAILED

failures:

failures:
    machine_operator::project_list::tests::project_list_rejects_wrong_scope_position_and_non_listing_values

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 52 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tasks --lib`
```

## 操作元とCLIの受付

AとBの実PTY・専用ソケットの対象試験1件、ローカルNDJSONの試験1件が通過した。対象の担当からBのルートを取得し、通常のペインを拒否した。同じペインで既存の本文読み取りと初回受付・親の実行停止も確認した。

## A/B・実OpenSSHの事前確認

実RustとNode.jsの拡張から起動した4つのPTYで、CLIがBのルートとサブディレクトリを各一件取得した。同名ディレクトリがあるAと結果を区別し、シンボリックリンク、越境、元のプロジェクトと回線の失効を確認した。本文と一覧の受付を同時に一件ずつ開き、三件目はbusyで拒否した。

```json
{"actual_open_ssh_project_read": true, "sdk_runs": ["rust", "node", "rust", "node"], "utf8_bytes": 65536, "directory_listings": 8, "read_and_list_share_capacity": true, "stopped_pane_denied": true, "closed_app_denied": true, "physical_replacement_denied": true, "disconnected_denied": true}
```

## 配布用ビルドの受け入れ

切り離したコミット `8ee96a5` と専用HOMEでRust 109件、Node.js SDK 14件、実プロセス結合4種が通過した。接続先Bで稼働する二種類の拡張から、操作元Aで合計4つの担当を起動した。操作元にも同名のサブディレクトリと異なるファイルを置き、ルートと子の一覧各4件、本文読み取り4件で接続先の結果を確認した。処理枠は読み取りと一覧を合わせて2件。既存の起動承認と追加指示、OpenSSHの中継も通過した。 [生ログ](external-machine-operator-project-list-r1.log) [証跡](external-machine-operator-project-list-r1.json)

- AC1 現在の担当から同梱CLIを実行し、環境・別run・通常ペイン・停止を拒否した。
- AC2 Bの元Actor、run、引受、固定した物理PJを照合した。取得中にPJが置き換わると結果を捨て、元に戻しても前の資格を返さない。
- AC3 ルートと子、シンボリックリンクと越境の拒否、通常一覧と同じ順序、最大のエスケープ済み一覧と出力の形を確認した。
- AC4 既存と同じ実行内の資格、専用チャネル、共通の期限と枠を確認した。受付を二件保持すると三件目を拒否した。
- AC5 実A/B・実PTY・OpenSSHで8件の一覧を取得し、Aの結果の混入、停止と回線・アプリ・PJの失効を検証した。

```text
smoke: pass (exit 0)
```

## 子で観測した元ルートの差し替え

サブディレクトリの項目を検査する直前にルートを置換した。子自身の位置不一致を認識して一覧全体を捨て、同じ時点でルートも再確認した。30件のファイル操作が成功した。修正前コミットに回帰試験だけ加えると、ルートを戻した後に古い部分一覧を返して失敗した。

```text
running 1 test

thread 'tokio-rt-worker' (2329117) panicked at crates/workspace-files/src/fs/tests.rs:603:27:
called `Result::unwrap_err()` on an `Ok` value: ListReply { path: RelativePath { bytes: 4 }, entries: [Entry { name: Name { bytes: 1 }, kind: File }], limited: false, skipped: 1 }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'fs::tests::scoped_subdirectory_list_rejects_a_root_swap_observed_in_the_child' (2329115) panicked at crates/workspace-files/src/fs/tests.rs:608:6:
called `Result::unwrap()` on an `Err` value: Internal
test fs::tests::scoped_subdirectory_list_rejects_a_root_swap_observed_in_the_child ... FAILED

failures:

failures:
    fs::tests::scoped_subdirectory_list_rejects_a_root_swap_observed_in_the_child

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 29 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-workspace-files --lib`
```

修正コミット `4c36bc5` の配布用ビルドでRust 110件、Node.js SDK 14件、実プロセス結合4種が通過した。取り消しと回収を含む既存の経路、実PTYからの一覧8件と本文4件、同時枠の拒否、サブディレクトリで認識した元ルートの失効を確認した。 [最終ログ](external-machine-operator-project-list-r2.log) [証跡](external-machine-operator-project-list-r2.json)

```text
smoke: pass (exit 0)
```
