# 検証 · エージェント会話の受取りとPJ保存

## T1 · 受取り要求

終了位置の加算上限を追加する前に、境界テストが拒否不足を検出した。

```text
running 1 test
test agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource ... FAILED

failures:

---- agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource stdout ----

thread 'agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource' (1104236) panicked at crates/protocol/src/agent_transfer/tests.rs:299:9:
assertion failed: matches!(ImportChunk::parse(value), Err(wire::Error::InputLimit))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 67 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-protocol --lib`
```

修正後のprotocolはライブラリー68件、frames 5件、native JSON 9件が成功。

## T2 · 完成した記録の検証

UTF-8の検査を一時的に置換読取りに変えると、不正バイトを含むオブジェクトの受理を検出した。実装を元に戻し、変更前のファイルと `cmp` で一致を確認した。

```text
running 1 test
test source::export::tests::rejects_incomplete_jsonl_wrong_engine_and_session_and_invalid_memory ... FAILED

failures:

---- source::export::tests::rejects_incomplete_jsonl_wrong_engine_and_session_and_invalid_memory stdout ----

thread 'tokio-rt-worker' (1108531) panicked at crates/agent-usage/src/source/export/tests.rs:444:60:
called `Result::unwrap_err()` on an `Ok` value: ()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'source::export::tests::rejects_incomplete_jsonl_wrong_engine_and_session_and_invalid_memory' (1108530) panicked at crates/agent-usage/src/source/tests.rs:42:42:
Error { kind: WorkerPanic, stage: Operation, os_code: None, effect: None, cleanup_incomplete: false }


failures:
    source::export::tests::rejects_incomplete_jsonl_wrong_engine_and_session_and_invalid_memory

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 41 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-agent-usage --lib`
```

修正後のagent-usageは42件成功。両エンジンでUTF-8が64KiBの境界をまたぐ試験、原文のdigest、完結行とメモ範囲を確認した。

## T3 · 指定PJへの作成専用公開

実サーバーfixtureの公開試験5件と作業メモ1件が成功。公開名の衝突で既存バイトを維持し、最初の物理確認と公開受付の間、公開受付と最後の確認の間で旧PJと新PJに完成物が出ないことを確認した。準備名の差し替えと未知データは残し、親同期だけ失敗させた場合は公開された具体的な3ファイルとReplaced効果を得た。作業メモ200件とhandoff及び準備の共存、201件目拒否、本文を確認した。persistのioテストは72件とdoctest 2件成功。サーバーのcheckは成功し、アーカイブの入口はT4で接続する。

## T4 · 索引、共有枠、期限

転送試験16件が成功。早すぎる完了と片の検証失敗の後は元の位置に送信でき、物理片の途中でI/Oが失敗すると受取りを失効させた。共有4枠には書き出しと受取りが2件ずつ入り、切断後の物理I/O回収前の5件目を拒否し、回収後に新たに開始できた。実時間を進めて開始10秒、片4秒、完了30秒、受領後5分を区別した。公開受付後は期限で応答が不明になっても同じ公開先に一件残った。

プール登録失敗時の復元だけを外すと、同じ位置を保持できないことをテストが検出した。変更を戻して元の内容と一致した。

```text
running 1 test
test runtime::work_transfer::import::tests::a_full_physical_pool_preserves_the_same_upload_position_for_retry ... FAILED

failures:

---- runtime::work_transfer::import::tests::a_full_physical_pool_preserves_the_same_upload_position_for_retry stdout ----

thread 'runtime::work_transfer::import::tests::a_full_physical_pool_preserves_the_same_upload_position_for_retry' (1135500) panicked at crates/server/src/runtime/work_transfer/import/tests.rs:405:9:
assertion `left == right` failed
  left: 4
 right: 3
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::work_transfer::import::tests::a_full_physical_pool_preserves_the_same_upload_position_for_retry

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 974 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T5 · 通常WSと選択中の中継

通常WSの実サーバー結合5件と実中継の入力フィルター1件が成功。両エンジンの上限片、別WS所有者と不正位置、完成物の既存HTTP確認、PJ設定の変更、同期失敗、公開後完了返信の喪失、他メソッドの大きな入力を観測した。実OpenSSHの悪い片と最大長の確認はT6。

## T6 · 実OpenSSHと受領手順

開発ビルドのAとBを隔離したOpenSSHで接続した。AからClaude Code・Codexの64KiBちょうどの片と末尾を送り、Bにだけ原文・案内・メモを保存し、独立SHA-256と中継HTTPで確認した。別メソッドおよび非canonicalの大きな片ではAからBへアプリケーションのフレームが出ない。計測用Bは全片検証後に公開受付を止め、Bの物理Peer終了を確かめてから回収した。新しい選択で旧受領IDを拒否し、既存の一件が読め、新規完成物と準備名が残らないことを確認した。配布候補の別作業ツリーでの再現はtest工程に記録する。
