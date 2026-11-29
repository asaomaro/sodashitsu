# 検証記録（実装中）

## T1 初回候補 v1

rootが実装担当の編集終了を確認し `cargo fmt`（--allなし）を実行。元候補の整形差はprivate `fmt-t1-first.log` に保存した。Rust/Cargo・質問fixture・Web関連の1495ファイルをSHA-256とmodeで固定。`source-freeze-t1-v1.json` SHA `bba261350553793fbe72ea25a8d8dd3b02bf503e12c1f72f680192e61f8f54ed`、実行後一致確認済み。

- `cargo test --release --locked -p sodashitsu-protocol --features json pane_question`: exit0、18 pass、0 fail。private `protocol-t1-v1.log`。
- `cargo test --release --locked -p sodashitsu-server --lib pane_question`: exit101、既存のソケット試験のSubmission型更新漏れでコンパイル失敗。private `server-t1-v1.log`。実行失敗や負対照の成功には数えない。全Cargo終了後に実装担当へ修正を戻した。

```text
error[E0308]: mismatched types
   --> crates/server/src/runtime/panes/tests/pane_question_socket.rs:103:43
103 |     view.respond(question.id, f.run, Some(json!({"confirm":"見ました"})))
    |                                      ---- ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ expected `Submission`, found `Value`
error: could not compile `sodashitsu-server` (lib test) due to 1 previous error; 3 warnings emitted
```

T1独立点検R1の追加検証2件も反映後、候補を再固定して検証する。実装・上流文書の検証は、work全体の受け入れ済みを意味しない。

## T1 修正済み候補 v2

rootのrelease/locked実行結果はprotocol 19件、serverの質問・ソケット・WS・ブリッジ・スコープ23件、CLI引数1件の重複しない43件が成功、失敗0件。`cargo fmt -- --check`、`git diff --check` もexit0。型更新漏れとT1独立点検R1の2件を修正し、R2は指摘0件。ソース1495ファイルのSHA/modeは実行後と負対照の復元後に一致した。[実行記録](evidence/t1-validation.json)

共有fixtureに6形式の初期値、条件付き設問、補足と正規化結果・無効な入力を含めた。合計上限は改行のJSONエスケープを含む実バイトで、補足なしとother/comments/noteを同時に付けた場合の両方を確認した。Textの能力・通知・失効と実遠隔WSの登録拒否も確認した。ローカル通常TUIと実Vueによる経路の受け入れはT2〜T4で確認する。

### 重要なサイズ境界の負対照

入力の実エンコード上限と比較を1バイトだけ緩めた版を実ビルド（exit0）し、境界テストは意図したassertでexit101になった。元ソースのbytes・mode・バックアップとの一致・SHAと全1495ファイルの一致を確認した後、保存済みの同じ正例テストbinary（SHA `20066833daf6347644e343e9d96d4596f2a9fc831c5b9037ebc2c129daf2ea67`）で同テストを実行しexit0。テストを追加で成功件数に足していない。private `budget-control-v1/{build,negative,positive}.log` とreceiptを保持する。

```text
running 1 test

thread 'pane_question::tests::encoded_submission_budget_is_exact_with_and_without_supplements' (1829314) panicked at crates/protocol/src/pane_question/tests.rs:716:9:
assertion failed: matches!(form.submission_outcome(submission), Err(Error::Limit))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test pane_question::tests::encoded_submission_budget_is_exact_with_and_without_supplements ... FAILED

failures:

failures:
    pane_question::tests::encoded_submission_budget_is_exact_with_and_without_supplements

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 159 filtered out; finished in 0.00s
```

```text
running 1 test
test pane_question::tests::encoded_submission_budget_is_exact_with_and_without_supplements ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 159 filtered out; finished in 0.00s
```
