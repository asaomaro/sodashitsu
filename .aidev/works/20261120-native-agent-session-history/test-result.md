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

## T2

実ファイルで古い候補と新しい候補、単一リンクの条件、時刻と重複、Codexヘッダーの不一致、置換、305候補から最新300件を照合した。一覧に載った保持対象は再開時も同じ検証規則で確認する。Codexの最新日付とファイル更新時刻が逆でも一覧と再開が同じ記録を選び、選ばれた候補が消えたときは残った行と `partial` を返した。ディレクトリー探索の期限後に別の子を開くことはない。現在の会話と利用状況を含むRust試験30件が成功した。

修正前の試験では、探索で余分に2ディレクトリーを開き、一覧と再開は別のCodex記録を選び、並行消失は `partial` に反映されなかった。

```text
$ cargo test --offline --locked -p sodashitsu-agent-usage source::history::tests
assertion `left == right` failed
  left: Some(6)
 right: Some(4)
assertion failed: proof.parent.ends_with("19")
assertion failed: search.partial
test result: FAILED. 3 passed; 3 failed; 0 ignored; 0 measured; 24 filtered out; finished in 0.11s
```

T2の再点検で、一覧は範囲内の候補を使う一方、再開がIDを先に絞ると範囲外にある同じCodexのIDを拾うことが分かった。1,001件の実ファイルで、一覧に出た日付 `20` の記録を再開する条件を確認した。

```text
$ cargo test --offline --locked -p sodashitsu-agent-usage resume_uses_the_same_bounded_candidates_as_a_partial_catalogue
assertion failed: proof.parent.ends_with("20")
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 30 filtered out; finished in 0.09s
```

一覧と再開で、探索と上限の適用を共有した後、再開で指定されたIDだけを選ぶ。修正後のRust試験31件はすべて成功した。
