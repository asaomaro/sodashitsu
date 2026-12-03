# 検証記録：Linux通常TUIのテキスト質問フォーム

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

## T3 再開後の初回候補 v1（2026-12-03）

停止後に進んだT2のコミット `b21697cd` とその検証記録を照合し、未コミットのT3を引き継いだ。Terraの編集停止後、rootが `cargo fmt`（--allなし、exit0）と1496入力ファイルのSHA/mode固定を実施。manifest `source-freeze-t3-v1.json` SHA `6e88a38b00691d183e5ad75a7cdda00e2a7bcad7002bdd9b973e6addf776d7a8`。

`cargo test --release --locked -p sodashitsu-tui --lib` は公開範囲の不足でexit101。テストは未実行で、負対照の成功にも数えない。raw `tui-t3-v1.log` を保持し、全Cargo終了後に修正を委譲した。

```text
error[E0603]: enum `FormAction` is private
    --> crates/tui/src/view/tab.rs:2758:31
     |
2758 |         use questions::form::{FormAction, FormView};
     |                               ^^^^^^^^^^ private enum
     |
note: the enum `FormAction` is defined here
    --> crates/tui/src/view/tab/questions/form.rs:23:1
     |
  23 | pub(super) enum FormAction {
     | ^^^^^^^^^^^^^^^^^^^^^^^^^^

error[E0603]: struct `FormView` is private
    --> crates/tui/src/view/tab.rs:2758:43
     |
2758 |         use questions::form::{FormAction, FormView};
     |                                           ^^^^^^^^ private struct
     |
note: the struct `FormView` is defined here
    --> crates/tui/src/view/tab/questions/form.rs:30:1
     |
  30 | pub(super) struct FormView {
     | ^^^^^^^^^^^^^^^^^^^^^^^^^^

For more information about this error, try `rustc --explain E0603`.
error: could not compile `sodashitsu-tui` (lib test) due to 2 previous errors

```

## T3 修正候補v2 / v3、独立再点検と負対照

v2はテスト呼出しの親モジュール指定3か所が不正でcompile exit101。テスト未実行であり負対照には数えない。raw `tui-t3-v2.log`。

```text
error[E0425]: cannot find function `question_form_batch` in module `super::super`
    --> crates/tui/src/view/tab/questions/form.rs:1259:50
     |
1259 |             let (edited, result) = super::super::question_form_batch(&mut view, &form, keys, false);
     |                                                  ^^^^^^^^^^^^^^^^^^^ not found in `super::super`
     |
help: consider importing this function
     |
1086 +     use crate::view::tab::question_form_batch;
     |
help: if you import `question_form_batch`, refer to it directly
     |
1259 -             let (edited, result) = super::super::question_form_batch(&mut view, &form, keys, false);
1259 +             let (edited, result) = question_form_batch(&mut view, &form, keys, false);
     |

error[E0425]: cannot find function `question_form_batch` in module `super::super`
    --> crates/tui/src/view/tab/questions/form.rs:1281:46
     |
1281 |         let (edited, result) = super::super::question_form_batch(&mut view, &form, keys, false);
     |                                              ^^^^^^^^^^^^^^^^^^^ not found in `super::super`
     |
help: consider importing this function
     |
1086 +     use crate::view::tab::question_form_batch;
     |
help: if you import `question_form_batch`, refer to it directly
     |
1281 -         let (edited, result) = super::super::question_form_batch(&mut view, &form, keys, false);
1281 +         let (edited, result) = question_form_batch(&mut view, &form, keys, false);
     |

error[E0425]: cannot find function `question_form_batch` in module `super::super`
    --> crates/tui/src/view/tab/questions/form.rs:1289:46
     |
1289 |         let (edited, result) = super::super::question_form_batch(
     |                                              ^^^^^^^^^^^^^^^^^^^ not found in `super::super`
     |
help: consider importing this function
     |
1086 +     use crate::view::tab::question_form_batch;
     |
help: if you import `question_form_batch`, refer to it directly
     |
1289 -         let (edited, result) = super::super::question_form_batch(
1289 +         let (edited, result) = question_form_batch(
     |

For more information about this error, try `rustc --explain E0425`.
error: could not compile `sodashitsu-tui` (lib test) due to 3 previous errors
```

v3はテストのパス指定と拡張キー配送を修正し、rootが整形後に1496入力を固定。`source-freeze-t3-v3.json` SHA `2eda286ac1cb26f9c7a3d99578c756f8adb36c4f06a5a9b872d536d773865e7d`。`cargo test --release --locked -p sodashitsu-tui --lib` は **279 passed / 0 failed / 0 ignored**、exit0。新規の再描画中編集・キー鮮度、分割ESC/CSI、UTF-8貼付け、拡張キー、条件と補足・順位・表、空multi、狭幅スクロールとカーソル追従を含む。独立再点検R2は指摘0件。

正例テスト実行ファイルを `positive-t3-v3/tui-tests`、SHA `dafaa2b1e922acfe21aff4812f0b5d594653d554eee2cdda9f66d1e7babdead8` として保存。各負対照は次の意味上の退行だけを戻し、実ビルドexit0後に対象1件を実行した。全1496入力のbytes/SHA/mode一致を確認し、同じ保存済み正例で対象1件が成功してから次へ進んだ。負対照は成功件数へ重複計上しない。

### redraw-input

再描画開始にsuspend_inputを戻すと通常編集のfirst readが失われる。 実ビルド0 → 意図したテスト101 → 全入力復元一致 → 同じ保存正例0。

```text
running 1 test

thread 'interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions' (1340204) panicked at crates/tui/src/interactive.rs:1273:13:
first read
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... FAILED

failures:

failures:
    interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 278 filtered out; finished in 0.00s
```

```text
running 1 test
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 278 filtered out; finished in 0.00s
```

### cursor-follow

長文テキストの追従先をカーソル行から欄先頭q_startへ戻すと末尾の終マーカーが画面から消える。 実ビルド0 → 意図したテスト101 → 全入力復元一致 → 同じ保存正例0。

```text
running 1 test

thread 'view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll' (1341002) panicked at crates/tui/src/view/tab/questions/form.rs:1319:9:
"\u{1b}[0m\u{1b}[2J\u{1b}[1;1HQuestion Form | 1/\u{1b}[2;1HLong\u{1b}[3;1Hsource\u{1b}[4;1H> Text\u{1b}[5;1H  line"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... FAILED

failures:

failures:
    view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 278 filtered out; finished in 0.00s
```

```text
running 1 test
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 278 filtered out; finished in 0.00s
```

[機械可読のT3検証記録](evidence/t3-validation.json)。T3は単体・接続フィードの範囲であり、workの正式受入と全体進捗加算はまだ行わない。

## T4 初回実PTY候補v1

固定した実製品 `candidate-t3-v3`（soda SHA `fe79fb91bb62768232d24d0c29334f7754fabdaffee1c5a7019d093d950e25d3`、sodactl SHA `5bde116d5b8a61140df3e59e9c3d8bf647d974bac3e15b810a38d695580285b5`）で3スクリプトを実行。初回singleはRICH_FORMの期待結果照合で失敗、formsは6形式と12問の結果を照合した後、終了時の画面復元の比較で失敗。成功扱いにはしない。実ログを以下に保持し、原因を調べてから修正する。

```text
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_terminal_questions.py <fixed soda> <fixed sodactl>
ok real answer across the existing management socket, with blocked paint and input/paste fenced
ok narrow real terminal can scroll long Unicode choices and Esc cancels the original CLI
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 246, in <module>
    main(*binaries)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 179, in main
    finish({"status": "answered", "answers": {"pick": "one"}})
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 60, in finish
    assert json.loads(result.read_text()) == expected
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 248, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/sodactl', '--isolated']' returned non-zero exit status 1.
```

```text
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_terminal_question_forms.py <fixed soda> <fixed sodactl>
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_forms.py", line 142, in <module>
    main(*binaries)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_forms.py", line 134, in main
    leave(terminal, end, attrs)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 83, in leave
    restored(terminal, start, attrs, 0, owned=True)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_input.py", line 90, in restored
    assert screen(terminal.data[:start]) == screen(terminal.data[:end])
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_forms.py", line 144, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_forms.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/sodactl', '--isolated']' returned non-zero exit status 1.
```

T4 ownership初回は実際の応答喪失後に自動再接続を期待して期限超過。製品はQuestionUnknownを表示し終了する経路のため、試験前提と実経路を照合する。browser初回はブラウザー表示後の2TUI描画待ちで失敗し、診断を増やして原因を調べる。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_ownership.py", line 112, in <module>
    main(*binaries)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_ownership.py", line 101, in main
    fixture.until(lambda: any(c.get('method') == 'question_subscribe_text'
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_ssh.py", line 34, in until
    assert time.monotonic() < deadline, 'private fixture deadline'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: private fixture deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_ownership.py", line 114, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_ownership.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/sodactl', '--isolated']' returned non-zero exit status 1.
```

```text
Running 1 test using 1 worker

(node:1379173) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/pane-question-tui.spec.ts:85:1 › browser and two default TUIs share questions and discard resolved drafts
  1) tests/pane-question-tui.spec.ts:85:1 › browser and two default TUIs share questions and discard resolved drafts

    Error: outer PTY did not display b'Six kinds'

      55 |     if (line.done) throw Error('PTY bridge exited');
      56 |     const message = JSON.parse(line.value);
    > 57 |     if (message.error) throw Error(message.error);
         |                              ^
      58 |     return message;
      59 |   }
      60 |   async ready() { expect((await this.next()).ready).toBe(true); }
        at Terminals.next (/workspaces/sodashiitsu-rust/web/tests/pane-question-tui.spec.ts:57:30)
        at Terminals.request (/workspaces/sodashiitsu-rust/web/tests/pane-question-tui.spec.ts:63:13)
        at /workspaces/sodashiitsu-rust/web/tests/pane-question-tui.spec.ts:99:23

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/pane-question-tui-browser--1b1d2-and-discard-resolved-drafts/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/pane-question-tui-browser--1b1d2-and-discard-resolved-drafts/error-context.md


  1 failed
    tests/pane-question-tui.spec.ts:85:1 › browser and two default TUIs share questions and discard resolved drafts
```

## T4 実PTY候補v2

formsは6形式（順位・表を実変更）、補足・条件欄hide-returnと非表示除外・改行・逆Tab・未変更edit・送信行Enter・12問と狭幅リサイズ・入力非漏出・画面復元までexit0。singleは任意textの空文字が結果へ混入する実不具合を検出した。期待値は変えずTUI serializer修正へ進む。ownerは描画遮断を始める前の同期不足でquestion_read待ちが期限超過し、初回ゲートの前提を修正する。

```text
ok real answer across the existing management socket, with blocked paint and input/paste fenced
ok narrow real terminal can scroll long Unicode choices and Esc cancels the original CLI
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 248, in <module>
    main(*binaries)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 181, in main
    finish({"status": "answered", "answers": {"pick": "one"}})
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 61, in finish
    assert actual == expected, f"CLI result actual={actual!r} expected={expected!r}"
           ^^^^^^^^^^^^^^^^^^
AssertionError: CLI result actual={'answers': {'pick': 'one', 'text': ''}, 'status': 'answered'} expected={'status': 'answered', 'answers': {'pick': 'one'}}
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 250, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/sodactl', '--isolated']' returned non-zero exit status 1.
```

```text
ok six-kind shared fixture over real CLI and TUI PTYs
```

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_ownership.py", line 142, in <module>
    main(*binaries)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_ownership.py", line 82, in main
    fixture.until(lambda: any(c.get('method') == 'question_read'
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_ssh.py", line 34, in until
    assert time.monotonic() < deadline, 'private fixture deadline'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: private fixture deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_ownership.py", line 144, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_question_ownership.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/sodactl', '--isolated']' returned non-zero exit status 1.
```

T4の新規実ブラウザーテストはv2で1件pass (14.9s)。その後、同じ質問への実応答競合を追加したv3も1件pass (28.6s)。ブラウザーの実際の回答要求を保留し、TUIの回答確定後に同じ要求を送ってサーバーのnot_foundを観測、後続質問も確定した。単一test内の複数操作とv2/v3の繰り返しは件数へ重複加算しない。

追加後のWeb型検査v1は新しいfixtureの環境変数の推論型によりexit2。実行時の動作は変えず `NodeJS.ProcessEnv` を明示した。

```text
tests/pane-question-tui.spec.ts(19,14): error TS2339: Property 'SODA_TOKEN' does not exist on type '{ HOME: string; XDG_STATE_HOME: string; }'.
tests/pane-question-tui.spec.ts(19,37): error TS2339: Property 'SODA_SESSION' does not exist on type '{ HOME: string; XDG_STATE_HOME: string; }'.
```

## T4 最終固定候補とコミット前の結合確認

任意textの空値のみ省略する修正後のフォームunit8件が成功（前の7件の再実行と新規1件。TUIの固有件数はT3と合計280件）。Web型検査v2、fmt check、diff checkもexit0。新規Web型注釈だけを直した最終1498入力 `source-freeze-t4-final-v2.json` SHA `06ab083baa7678002c8963099f1b212bf6acf619817002e90660b9171e45f65f` と、実行に必要なscripts等173入力が一致した。

修正前の保存済み実製品（ビルド0）に**最終版と同じスクリプト**を実行すると、任意textの余分な空文字でexit1。ソースを再変異させず、実ビルド済みの原版と修正版を用いた回帰の負対照である。

```text
ok real answer across the existing management socket, with blocked paint and input/paste fenced
ok narrow real terminal can scroll long Unicode choices and Esc cancels the original CLI
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 262, in <module>
    main(*binaries)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 195, in main
    finish({"status": "answered", "answers": {"pick": "one"}})
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 65, in finish
    assert actual == expected, f"CLI result actual={actual!r} expected={expected!r}"
           ^^^^^^^^^^^^^^^^^^
AssertionError: CLI result actual={'answers': {'pick': 'one', 'text': ''}, 'status': 'answered'} expected={'status': 'answered', 'answers': {'pick': 'one'}}
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py", line 264, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_questions.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/question-forms-primary/candidate-t3-v3/sodactl', '--isolated']' returned non-zero exit status 1.
```

修正後の `candidate-t4-emptytext-v1`（soda SHA `fa9adc9a4c6e6550ef30b05ad87521d9095ffd407ab93cea4b8e303c78506aea`、sodactl SHA `5bde116d5b8a61140df3e59e9c3d8bf647d974bac3e15b810a38d695580285b5`）で同じ最終スクリプトを含む3本がすべて成功。実CLIの1・9候補、6形式・補足・条件、1920バイトのUnicode貼付け、超過拒否、12問の狭幅操作、ACK待ち・初回と再描画の入力隔離・同一read、応答喪失と再送なし・新規接続後の次問、元のrunへの復帰と端末復元を含む。

```text
$ ./scripts/smoke --tui-question-forms
ok real answer across the existing management socket, with blocked paint and input/paste fenced
ok narrow real terminal can scroll long Unicode choices and Esc cancels the original CLI
ok another screen's answer and a real deadline restored the same interactive tab
ok Ctrl+B q restored the outer terminal while the last question expired without a duplicate answer
ok fixed tabs do not register, a fresh default attachment does, and origin run stop closes the form
six-kind identity: {"question_id": "3df0b6d9-e351-44fe-bf78-95545cfe6388", "run_id": "13557c05-cc2b-491d-8d7f-d8ef2e99c9b3"}
ok six-kind shared fixture over real CLI and TUI PTYs
ok same-read decision fence and lost response with no replay
```

```text
$ pnpm exec playwright test --config playwright.question-tui.config.ts
Running 1 test using 1 worker

(node:1385772) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/pane-question-tui.spec.ts:100:1 › browser and two default TUIs share questions and discard resolved drafts
  1 passed (22.5s)
```

[機械可読T4検証記録](evidence/t4-validation.json)。正式なコミット済み外部worktreeスモークは次工程で行う。初回失敗・負対照と修正後の繰り返しを成功件数に二重計上しない。

## 正式起動確認と受け入れ基準

コミット `9f409be0d5f1b725445e92beccc09a771b9bd240` の外部worktreeで、同じ固定製品を使う正式 `aidev smoke` がexit0。1498入力と実行用173入力、バイナリSHAは実行前後に一致し、rootのaidev設定はbytes・mode・cmpで復元した。Node依存は既存node_modulesを参照し、インストール・Web再ビルドはしていない。[正式receipt](evidence/formal-smoke.json)

```text
$ ./scripts/aidev smoke
smoke: 20261129-native-tui-question-forms
$ cd /workspaces/sodashiitsu-rust-smoke-question-forms && ./scripts/smoke --tui-question-forms
ok real answer across the existing management socket, with blocked paint and input/paste fenced
ok narrow real terminal can scroll long Unicode choices and Esc cancels the original CLI
ok another screen's answer and a real deadline restored the same interactive tab
ok Ctrl+B q restored the outer terminal while the last question expired without a duplicate answer
ok fixed tabs do not register, a fresh default attachment does, and origin run stop closes the form
six-kind identity: {"question_id": "f372d2d1-1883-401b-aefb-9ba364b50a78", "run_id": "8483b0fb-fc51-44cd-8557-baa2419e5727"}
ok six-kind shared fixture over real CLI and TUI PTYs
ok same-read decision fence and lost response with no replay
smoke: pass (exit 0)
```

| 基準 | 判定と根拠 |
| --- | --- |
| AC1 | pass: 実CLI・実PTYで6形式と取消、実管理WSの質問ID・runと本文取得の一致、厳密JSONと終了0。 |
| AC2 | pass: 順・表の既定と変更、条件hide-returnと非表示除外、必須訂正、変更済み・未変更editのedited。 |
| AC3 | pass: 同時接続した2TUIをペインに保ち、実ブラウザーの画像・音声・成果物を閲覧・回答・取消。T1能力・ブリッジとT2既存媒体18件も照合。 |
| AC4 | pass: 2TUIとブラウザー同一問、実応答を競合させ先着のみ確定し後着not_found、次問・旧下書き破棄、期限・run終了・明示的接続再取得を実行。登録資格と遠隔境界はT1の実WS試験。 |
| AC5 | pass: 受理済み入力ACK待ち、描画前・中の入力、同一read決定の破棄、実応答喪失でunknown表示・終了1、送出1回、次の明示接続から次問。 |
| AC6 | pass: 12問、1920-byte日本語・結合文字、超過貼付け拒否、狭幅で末尾まで到達・編集・リサイズ後の同じJSON。合計の実バイト境界はT1。 |
| AC7 | pass: 実CLIで1・9候補の番号、別入力Enter、Esc、元runの描画・通常入力。 |
| AC8 | pass: 共通fixtureの初期値・Other・コメント・備考、TUI/VueとCLI結果、T1の無許可・未知・非表示・衝突の拒否。 |
| AC-I1 | pass: 発信元・ID/run表示、他画面完了と期限・run失効で閉じる、次問に旧下書きなし。 |
| AC-I2 | pass: Enter改行、Ctrl+Sと送信行Enter、Esc、必須エラーからの訂正。 |
| AC-I3 | pass: Tab/逆Tab・候補・順位・表・Unicode本文・スクロール・リサイズ・送信・復帰を実PTYキーで操作。 |
| AC-I4 | pass: 条件欄非表示・再表示、必須エラーの焦点、12問の末尾到達とresize、閉鎖後に同じ現runへ入力。 |
| AC-I5 | pass: 番兵の受信を厳密照合しフォームキー・貼付けの漏出なし。Ctrl+B q・unknown終了後に外側画面とtermiosを復元。 |

件数は固有539件（T1 Rust43、T2 Web unit194、T3/T4 TUI279＋新規1、既存ブラウザー18、新規ブラウザー1、実PTYスクリプト3）。TUIの関連7件再実行、正式スモークの同じ3本、候補再試行・負対照は重複加算しない。最終失敗0・skip0。過去の失敗は本文に保持した。

## 未検証の穴と対象外

本workの受入対象はLinuxローカル通常起動TUI。固定ペイン・タブは新規購読しないことを確認。既存SSHのSingle範囲は保持し、新規Textは遠隔ブリッジに登録しない。Windows/macOS、独立TUIの遠隔Text拡張は受入済みにしない。fresh final reviewは別コンテキストで残指摘0。main統合はdeliverで行う。

## deliverの進捗同期検証

集計補助のprogressNoteを導入し、固定noteは元の定義に復元。初回比較の生出力は次のとおり。受入得点をこの失敗した比較から算出していない。

```text
error: definition changed without a baseline version change
```

修正後の `python3 scripts/migration-progress.py --check` と元JSONとの `--previous ... --json` はexit0、比較kindはprogress。基準・重みを変更せず81.18643794016928%、132/225段階、45/67完全受入。補足だけを除いた場合のscore・定義不変、受入/未完了双方の表示、空補足の拒否、固定note変更の拒否の4条件も成功。[進捗差分](evidence/progress-delta.json) [補助検証](evidence/progress-note-validation.json)

```text
ok progressNote does not change score, definitions, weights or comparison classification
ok accepted and remaining narratives use progressNote
ok blank progressNote rejected
ok fixed baseline note mutation still rejected
```

これはdeliverの集計補助の確認であり、製品固有539件とは分けて記録する。独立focused再点検は残指摘0。

## 最終strict検査

```text
$ ./scripts/aidev verify --strict
verify: 20261129-native-tui-question-forms
  OK
```
