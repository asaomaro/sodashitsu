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

## T2 Vueの候補検証（結合検証前）

初回v1の質問関連unitは19件成功。全体の型検査は、現行Submission型への呼び出し更新が `client.test.ts` の2か所で漏れていたためexit2。raw `web-build-t2-v1.log` を保存した。APIに旧引数を救済する分岐は加えず、同じ現行呼び出し元を更新した。

```text
tests/client.test.ts(1511,50): error TS2353: Object literal may only specify known properties, and 'reply' does not exist in type 'QuestionSubmission'.
tests/client.test.ts(1537,53): error TS2353: Object literal may only specify known properties, and 'reply' does not exist in type 'QuestionSubmission'.
```

独立点検で見つかった空の必須textの条件と、rootの一次点検で見つかった任意singleの「その他」の直接解除も修正した。後者は独立したチェックボックスで解除できるようにし、実CLI/ブラウザー用の検証を追加した。Rustの共有fixtureは変更していない。

v2の `pane-questions.test.ts`・`question-screen.test.ts`・`client.test.ts` は3ファイル193件すべて成功。必要な `pnpm --dir web build`（全体の型検査を含む）もexit0。既存のNode/pnpmと開発依存を使い、インストールしていない。ソース1495ファイルをSHA/modeで固定し実行後一致を確認、manifest SHA `5d33300c5ff1030a385b9356f43701db5f818337dc144d5d9c76344078cdd661`。

### 空文字の条件評価の負対照

修正箇所だけを元に戻して新unitを新規Vitestプロセスで実行し、構文・型エラーではなく `first,follow` と `first` の可視IDの差でexit1。元ソースのbytes・mode・バックアップ一致・SHA、全1495ソース、package/lock、固定のNode/pnpmを確認して復元し、同じ正例の入力ソースと同じテストを再実行してexit0。JSの単体テストでありRustテストbinaryの再利用とは区別する。private `empty-text-control-v1` に全raw/receiptを保持し、再実行は成功件数へ加えない。

```text
 FAIL  tests/pane-questions.test.ts > pane questions wire > empty required text does not satisfy an empty-string condition
AssertionError: expected [ 'first', 'follow' ] to deeply equal [ 'first' ]

- Expected
+ Received

  [
    "first",
+   "follow",
  ]

 ❯ tests/pane-questions.test.ts:75:74
     73|     const draft = initialQuestionAnswers(pending.form);
     74|     expect(draft.first).toBe('');
     75|     expect(visibleQuestions(pending.form, draft).map(field => field.id…
       |                                                                          ^
     76|     expect(() => submitQuestion(pending, { answers: draft })).toThrow(…
     77|   });

```

実ブラウザー用にweb/distの6ファイルを固定。app.js SHA `9a30b12c442f9df5490d6912223b5bac637cf9b952724ccc144f97a24c3d32c7`。`candidate-t2-v2` の `soda`（SHA `2f072e88984c8ecf3c67e2a8c0e571974af357e38120dd14bb2e9dc556bfd2b1`）・`sodactl`（SHA `5bde116d5b8a61140df3e59e9c3d8bf647d974bac3e15b810a38d695580285b5`）で `web/playwright.pane-questions.config.ts` を実行したところ、18件中17件成功・1件失敗。画像・音声ケースで未選択の任意 `multi` が `aside: []` として送られていた（private `browser-t2-v2.log`）。

## T2 修正済み候補 v3 / v4 と実ブラウザー再検証

`web/src/pane-questions.ts` の `questionResponse` で空の `multi` キーを省略するよう修正し、v3の `pnpm --dir web build`（exit0、`web/dist/assets/app.js` SHA `16aeb5afb3c67a3a00b494daa78ed197e6dbefabbfab59b38ffe8afa5322acd1`）を実行。さらに `web/tests/pane-questions.test.ts` の回帰テスト `omits empty multi selections while enforcing required answers` を `toMatchObject` から `toEqual` による厳密比較へ改め、1495ファイルを `source-freeze-t2-v4.json`（SHA `636e5ae6ca2be615d84885a13a15dd06dc30e75b80629d5a09fdaca42fc909cf`）で固定した。

- Vitest 質問関連3ファイル（`pane-questions.test.ts`・`question-screen.test.ts`・`client.test.ts`）: 194件すべて成功（失敗0件）。
- 空 `multi` の負対照（`empty-multi-control-v1`）: `questionResponse` の空 `multi` 省略ガードだけを外した版で同テストを実行し、`AssertionError`（`answers: { many: [] }` と `{}` の不一致）で exit1。元ソースの bytes・mode・`t2-v4` 全1495ファイルのSHA一致を確認して復元後、同テストで exit0。
- 実ブラウザー（`candidate-t2-v3`、`soda` SHA `742bd91238ce8e9e4e1ccaee38a9d7194cd3afb2f0f87c257f9bd8cda97124b3`、`sodactl` SHA `5bde116d5b8a61140df3e59e9c3d8bf647d974bac3e15b810a38d695580285b5`、埋め込みassets一致、`SODA_SERVER_BIN` / `SODA_TEST_SODACTL_BIN` 指定）: `web/playwright.pane-questions.config.ts` で 18 passed (57.5s)、失敗0件。 [実行記録](evidence/t2-validation.json)

```text
 FAIL  tests/pane-questions.test.ts > pane questions wire > omits empty multi selections while enforcing required answers
AssertionError: expected { …(4) } to deeply equal { …(4) }

- Expected
+ Received

  {
    "action": "answer",
-   "answers": {},
+   "answers": {
+     "many": [],
+   },
```
