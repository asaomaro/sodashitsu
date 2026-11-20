# 検証 · 過去のエージェント会話の検索と再開

## T1

固定TypeScriptの最初の利用者発言とcwdの例、Codexの先頭情報、Unicode切詰め、201件からの件数制限、JSONの実バイト数を照合した。新規試験を含め、利用状況クレート24件、プロトコル60件と統合14件が成功した。

一覧のIDに汎用の型を使った段階では、再開要求が拒否する `--help` を行に載せられた。

```text
$ cargo test --offline --locked -p sodashitsu-protocol --features json catalogue_does_not_advertise_an_unusable_resume_id
assertion `left == right` failed
  left: Array [Object {"cwd": Null, "kind": String("claude"), "session_id": String("--help"), "title": String("unusable"), "updated_at": Number(1)}]
 right: Array []
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 59 filtered out; finished in 0.00s
```

一覧・再開の両方で同じ検証済み型を使い、フラグの形を拒否し、一欄の出力を実際に再開要求の入力へ渡して確認した。
