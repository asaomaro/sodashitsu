# 点検 — 担当MCPの固定プロジェクト読み取り

## タスク点検ログ

- T1の点検で、0バイトのフォールバックを認可失効かつ通信期限内に限定した。通常のタイムアウトとI/Oの失敗を `stale_pane` に分類しない。独立再点検は指摘0件。実ペインで通常応答・B由来の拒否・1バイト送信後のEOFの3件が通過した。

- T2はCLIと同じ入力型・固定ペイン・応答照合へ結線した。不正入力、既定値、検索の上限付近の有効な応答と部分結果を含むRust8件が通過し、独立点検は指摘0件。

- 横断点検を受け、実際のMCPとCLIの呼び出し位置とAの作業ルートの両方に同名異内容を用意した。Bの本文・一覧・検索との比較でどちらのAを参照した場合も検出できる。横断再点検は指摘0件。

### T1の負の対照

ペインの書き込みをrunだけの同期に戻し、部分送信でも拒否行を追加するコードで対象を再ビルドした。正のデータとB由来の拒否が漏れ、部分送信の末尾に拒否が足されて3件とも失敗した。復元したソースが元ファイルと一致することを `cmp` で確認した。

```text
running 3 tests

thread 'runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_closes_an_incomplete_line_after_held_login_revocation' (1805350) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:89:9:
assertion `left == right` failed
  left: [123, 123, 34, 101, 114, 114, 111, 114, 34, 58, 123, 34, 99, 111, 100, 101, 34, 58, 34, 115, 116, 97, 108, 101, 95, 112, 97, 110, 101, 34, 125, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 49, 125, 10]
 right: [123]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_closes_an_incomplete_line_after_held_login_revocation ... FAILED

thread 'runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_b_refusal_after_held_login_revocation' (1805351) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:92:9:
assertion `left == right` failed
  left: Some(Rejected(InvalidRequest))
 right: Some(Rejected(StalePane))
test runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_b_refusal_after_held_login_revocation ... FAILED

thread 'runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_complete_body_after_held_login_revocation' (1805352) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:92:9:
assertion `left == right` failed
  left: None
 right: Some(Rejected(StalePane))
test runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_complete_body_after_held_login_revocation ... FAILED

failures:

failures:
    runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_closes_an_incomplete_line_after_held_login_revocation
    runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_b_refusal_after_held_login_revocation
    runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_complete_body_after_held_login_revocation

test result: FAILED. 0 passed; 3 failed; 0 ignored; 0 measured; 838 filtered out; finished in 0.18s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 最終独立レビュー R1

- [should] AC2で、保持ログインの失効と競合した同じ要求について、公開処理から実MCPクライアントの応答IDと拒否まで確認する。現行の実ペインと切断後の実MCPの試験だけでは、同じ一件が通る経路を試していない。

同梱の `sodactl work mcp` を実プロセスで起動する試験を追加した。Bの正常応答とB由来の拒否をそれぞれ最初の書き込みの直前に止めてログアウトし、同一IDのMCP応答が `ProjectReadError/stale_pane` になることを確認した。パスは実PTYの環境から取得し、試験を `scripts/smoke --machine-operator` に登録した。

公開処理からファイルのローカル拒否を一時的に除くと、次のとおりクライアントが `project file reply is invalid` を返して試験が失敗した。復元したコードは `cmp` で退避前と一致した。

```text
running 1 test

thread 'runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_mcp_preserves_request_id_after_held_login_revocation' (1855042) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:89:9:
assertion `left == right` failed
  left: Object {"error": Object {"message": String("project file reply is invalid"), "name": String("ProjectReadError")}}
 right: Object {"error": Object {"message": String("stale_pane"), "name": String("ProjectReadError")}}
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_mcp_preserves_request_id_after_held_login_revocation ... FAILED

failures:

failures:
    runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_mcp_preserves_request_id_after_held_login_revocation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 841 filtered out; finished in 0.12s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 最終独立レビュー R2

R1の指摘は解消。必須・推奨の残指摘は0件。R2のログと実行コミット、SHA-256を確認した。検証記録の表現に関する注記1件を反映し、R1から参照した結果とR2で実行した試験を明記した。

任意注記として、子のEOF処理が将来退行した場合は現状のsmoke全体の期限で検出する。MCPのペイン通信には操作個別の期限があり、今回の実行では両ケースとも子が正常に終了した。
