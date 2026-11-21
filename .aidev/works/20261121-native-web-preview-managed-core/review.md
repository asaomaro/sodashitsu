# 独立点検 · 手動・自動で共有するRustプレビューヘルパー

## 要件

- R1 should。実起動のコマンド、AとBの接続、Bだけの閉鎖とAの継続をAC1に記した。
- R1 should。AC2に、表示先の入力元、呼出し元の停止と管理経路切断の個別試験、同じポートへの再接続と上流EOFを記した。
- R1 should。AC3に、既存契約への参照、上限、送信前・送信済み・容量拒否で実際に観測する要求の回数を記した。
- R1 should。AC4に試験用Rustの呼出し元を示し、外部worktreeでの試験コマンドを固定した。

R2の残指摘は0件。

## 設計

- R1 should。実WSの最初のwelcome、UUIDの出所、接続失効時に追加要求が出ない境界を記した。
- R1 should。割当てが通知する実ブラウザーのOriginの出所と、準備通知の各項目を記した。
- R1 should。今回の要求が `start_send` 前か後かで実書込みと結果不明を扱い、確証が無い送信の追送をしないことを明記した。
- R1 should。実ソケットの開始期限・枠とサイズ・失われた返信・容量拒否について、各入力と実受信の件数を明記した。

設計R2の残指摘は0件。

## 構造設計

- R1 should。矢印をクレート依存とし、CLI・共通WSと試験管理役の実際の利用経路を記した。
- R1 should。準備通知をコールバックとし、割当て完了前の停止と接続の回収を記した。
- R1 should。ACを試験に対応付け、管理側とアプリ上流、待受、呼出し元が何を観測するかと外部worktreeのコマンドを記した。

構造設計R2の残指摘は0件。

## タスク

- R1 should。T1に、実WSのwelcome、誤形式・期限時の物理送出なしと、確定拒否・相関不正・送信後の切断の入力を記した。
- R1 should。T2のControlを実WSで動かし、応答が消えた書込み1件と確定容量拒否で全2件以下を観測する条件を記した。
- R1 should。T3の管理役注入と上流実TCP、未完了の割当てで準備通知・待受を作らない条件を記した。

タスクR2の残指摘は0件。

## T1の点検

- R1 must。フレームのバッファ開始から確定応答まで再利用を止める。期限と呼出し途中の取消の双方で、同じソケットの次の操作が旧要求を流さないことを実TCPで確認する。[conv:regression-negative-control]

次の呼出しを拒否するガードだけを外した際は、両方の旧要求が次の呼出しで物理送出された。復元後に元のファイルとの一致を `cmp` で確認した。

```text
running 1 test

thread 'ws_client::tests::an_ambiguous_buffered_request_cannot_be_flushed_by_a_later_call' (569895) panicked at crates/sodactl/src/ws_client/tests.rs:196:5:
assertion `left == right` failed: a later call flushed the old request
  left: [true, true]
 right: [false, false]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test ws_client::tests::an_ambiguous_buffered_request_cannot_be_flushed_by_a_later_call ... FAILED

failures:

failures:
    ws_client::tests::an_ambiguous_buffered_request_cannot_be_flushed_by_a_later_call

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 89 filtered out; finished in 0.13s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

T1 R2の残指摘は0件。共有Socketの4件と配布CLIの90件が通った。既存のHTTP upgradeと実TCPの再利用も検証した。
