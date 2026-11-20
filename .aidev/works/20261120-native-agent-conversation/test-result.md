# 検証 · 現在のペインの会話記録

## T1の負対照

修正前の抽出・カーソル契約で、追加した三つの条件が失敗した。

```text
$ cargo test --offline --locked --no-fail-fast -p sodashitsu-agent-usage -p sodashitsu-protocol --features sodashitsu-protocol/json --lib conversation
test conversation::tests::filters_codex_meta_generated_and_tool_records_using_native_shapes ... FAILED
test conversation::tests::oversized_record_followed_only_by_an_unfinished_line_has_no_continuation_yet ... FAILED
assertion `left == right` failed
  left: 3
 right: 2
assertion failed: !page.more
test result: FAILED. 5 passed; 2 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.07s
test agent_conversation::tests::request_only_accepts_current_identifiers_and_bounded_cursors ... FAILED
cursor
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 54 filtered out; finished in 0.00s
```

## T1の結果

- `cargo test --offline --locked -p sodashitsu-agent-usage -p sodashitsu-protocol --features sodashitsu-protocol/json` は読み取り側16件とプロトコル70件が成功した。
- 固定版の105件を100件と5件に分け、各メッセージの元バイト位置、本文、ロールと時刻を確認した。Codexのテキストとメタ・システム・非テキストを区別した。
- 未完行の追記、16MiB境界の両側、Unicode文字境界、実WSに渡せるJSONサイズと次のページへの継続、明示nullと不正な位置の型を確認した。

## T2の負対照

実記録を候補取得とopenの間で移動し、別の実記録へ改行位置も変えて置換した。修正前に両方の期待値が失敗した。

```text
$ cargo test --offline --locked -p sodashitsu-agent-usage --lib source::conversation
test source::conversation::tests::retries_when_the_chosen_record_disappears_after_metadata_lookup ... FAILED
test source::conversation::tests::cursor_resumes_after_append_but_rejects_replacement_and_non_newline_boundaries ... FAILED
assertion `left == right` failed
  left: None
 right: Some("読み直した記録")
assertion `left == right` failed
  left: InvalidLimit
 right: ConditionChanged
test result: FAILED. 3 passed; 2 failed; 0 ignored; 0 measured; 16 filtered out; finished in 0.00s
```

## T2の結果

- `cargo test --offline --locked -p sodashitsu-agent-usage` は21件成功した。既存の利用状況、Claudeの新しい記録、Codexの同名異ID、リンク拒否も確認した。
- 候補の名前を実際に移動させると、同じ期限で再探索して次の記録を読んだ。追記は以前のカーソルで一回だけ読めた。改行位置も変わる置換は変更として扱い、現在のファイルの行途中は入力として拒否した。
- 実疎ファイルの2GiBちょうどの位置は再利用でき、1バイト超過の記録は選ばれなかった。

## T3の結果

- 実サーバーのペイン報告系61件が成功した。内訳に現行WebSocketの会話5件と、利用状況HTTP・質問の既存試験を含む。
- 会話の取得中も同じWSでping応答を得た。接続ごとに1件を受理し、会話WSと現在の利用状況HTTPで共有2枠を埋めたとき3件目を拒否した。元の報告の切替でどちらも古い本文を返さず、新しい本文を取得できた。
- 返信のJSONを準備した後に実runを停止すると `agent_changed` を返した。再起動後は別のrunから現在の会話を取得できた。期限とログアウトでは旧本文を返さず、回収後に再度読めた。
- 通常のWS切断とサーバー停止では、検証済みFDを開いた後に実処理を止めた。取消が届いたことを観測し、FDを手放すまで容量とサーバー停止が待機したことを確認した。解放後は次の読取りまたは停止が完了した。

## T4の負対照

現行WSのactorを認めるだけの実装は、ペイン報告の読取りが通常ログイン限定の入口を通っていた。通常のBでは記録が読めた同じ組を、実OpenSSHでは拒否した。

```text
$ python3 scripts/smoke_agent_conversation.py target/debug/soda target/debug/sodactl
    assert 'result' in reply, reply.get('error')
AssertionError: {'code': 'authentication_required'}
```

```text
$ cargo test --offline --locked -p sodashitsu-server --lib scoped_agent_conversation
test runtime::machines::scope::tests::conversation::scoped_agent_conversation_retires_old_ssh_and_holds_the_current_b_record ... FAILED
called `Result::unwrap()` on an `Err` value: Elapsed(())
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 932 filtered out; finished in 4.08s
```

読取りの認可をBの現行TerminalClientと対応する資格の組に限定し、同期送信でも既存の接続先のアタッチ状態を確認する経路に変えた。報告一覧・利用状況HTTPの入口は従来の認可に従う。

Bの接続を閉じたときもBのWebSocket運搬、認証情報と接続リースを生かす試験を追加した。符号化済みの返信の同期受付からアタッチ状態の確認だけを一時的に外すと、`authentication_required` の検査が実際に失敗した。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib conversation_publication_rejects_detached_b_peer
assertion `left == right` failed
  left: Null
 right: "authentication_required"
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 933 filtered out; finished in 0.04s
```

## T4の結果

- SSHスコープの回帰試験は62件成功、既存6件は対象外のためignored。接続先の検証済みFDを開いた後の取消と枠の回収、新しい接続での再受付、A側の送信直前の遮断を観測した。
- Bに直接つないだ運搬を使う試験は1件成功した。符号化後にBの物理接続を失効させ、Bの同期受付が本文を渡さず `authentication_required` を返すことを観測した。
- 実OpenSSH経由で、隔離A・Bに同じ会話IDを置いても異なる本文を取得した。AでBの識別子を指定した要求は拒否された。Bへの返信がSSHの中継に入った所で切断すると旧WSは本文なしで閉じ、再接続後のBのWSでBの本文を取得した。

## 全体点検の負対照

通常WebSocketで符号化済みの返信を止め、同じrunで会話の開始報告を切り替えた。旧会話の終端を待っている処理を残し、旧世代の参照が生きた状態で同期受付そのものを検査した。同期受付から世代の開閉確認だけを外した試験の出力を示す。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib current_conversation_socket_checks_the_report_at_final_transport_acceptance
assertion `left == right` failed
  left: Null
 right: Object {"code": String("agent_changed")}
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 934 filtered out; finished in 0.05s
```

世代の確認を戻すと、会話切替とrun停止で送信を止める実WSの検証が2件とも成功した。旧要求は `agent_changed` を返し、新しい要求で現在の会話を取得した。
