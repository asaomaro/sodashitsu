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

## 外部作業ツリーの準備

起動確認の最初の呼び出しで相対参照 `HEAD` を渡したため、別作業ツリーに残っていた質問の候補 `7a5ef082` が選ばれた。そのコミットには会話の起動確認が含まれないため、コマンドが失敗した。メイン作業ツリーで候補を解決し、完全なコミットID `eadc8991e6922ae8447bc0c67233ad70e1a055a9` を明示して再実行した。

```text
HEAD is now at 7a5ef082 test(questions): submit from the form with keyboard input
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-conversation
smoke: fail (exit 2, 3 本)
```

正しい候補での外部作業ツリーの初回は、既存のGit差分の実行プログラムを使う確認だけが失敗した。同じreleaseバイナリでその一件を単独で実行すると成功した。先行の質問の受け入れ候補のreleaseバイナリでも、同じ一件は成功した。Git差分の実装とfixtureに、この作業の差分は無い。コミットを変えず、外部試験を再実行する。

```text
---- runtime::git_history::diff::tests::git_commit_diff_uses_the_first_parent_and_nearest_project_scope stdout ----

thread 'runtime::git_history::diff::tests::git_commit_diff_uses_the_first_parent_and_nearest_project_scope' (670346) panicked at crates/server/src/runtime/git_history/diff/tests.rs:204:6:
called `Result::unwrap()` on an `Err` value: Failed

test result: FAILED. 926 passed; 1 failed; 8 ignored; 0 measured; 0 filtered out; finished in 215.98s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
smoke: fail (exit 101, 3 本)
```

```text
# 配布候補で該当テストだけを実行
test runtime::git_history::diff::tests::git_commit_diff_uses_the_first_parent_and_nearest_project_scope ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 934 filtered out; finished in 0.09s

# 先行の質問の配布候補で該当テストだけを実行
test runtime::git_history::diff::tests::git_commit_diff_uses_the_first_parent_and_nearest_project_scope ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 926 filtered out; finished in 0.07s
```

## 配布候補の受け入れ

別作業ツリーを候補 `eadc8991e6922ae8447bc0c67233ad70e1a055a9` に固定し、releaseの会話の読み取り、プロトコル、サーバー、統合試験と起動を確認した。最初に失敗した既存Git差分試験も再実行では成功した。

| 基準 | 判定 | 観測 |
| --- | --- | --- |
| AC1 | 合格 | 固定TypeScriptと同じ105件を100件と5件に分け、順序・恒久ID・行途中の拒否、Claudeのツール結果の除外、Codexの入力文を確認した。 |
| AC2 | 合格 | 開いたFDで、先頭と末尾による続き位置、書き込み途中の次回取得、Unicode、巨大行、2GiB上限、同名Codex候補の報告IDと置換を確認した。 |
| AC3 | 合格 | 通常ログインと実OpenSSHで実際に異なる本文を取得した。旧runと同runの旧会話、通常ログアウト、接続の終了、AとB両端の失効、FDの実処理が終わる時点の回収を観測した。 |

### 起動確認

```text
HEAD is now at eadc8991 test(conversation): reject replaced reports at socket acceptance
smoke: 20261120-native-agent-conversation
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-conversation
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 56 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 927 passed; 0 failed; 8 ignored; 0 measured; 0 filtered out; finished in 216.07s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
ok isolated OpenSSH: A and B records, stale scope closed before body, fresh B context
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && git diff --exit-code HEAD
smoke: pass (exit 0, 3 本)
```

### 未検証の範囲

- サーバー試験では既存8件をignoredとした。外部契約の起動確認には隔離ペインで実 `sodactl` に公式形式のfixtureを渡し、実OpenSSHで本物の記録ファイルを読んだ。Claude Code／Codexの実アカウントでフックを発火させる試験と、画面表示はこの作業の検証範囲に含まれない。

## 最終レビュー R1の修正

隔離した同じrun・同じUUIDに、Claude CodeとCodexの異なる実記録を置いた。Claudeの本文を取得した後、Codexの開始報告が受理されてから旧Claudeの要求を送る。要求の種類を受け取っても現在の報告の種類を照合しない場合は、応答が成功になってしまい、`agent_changed` の検査が失敗した。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib current_conversation_does_not_read_a_different_engine_with_the_same_id
assertion `left == right` failed
  left: Null
 right: Object {"code": String("agent_changed")}
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 935 filtered out; finished in 0.04s
```

要求の `kind` を必須にし、現行の報告と種類・会話IDの組を照合してから読み取るようにした。

修正後は、旧エンジンの要求を本文なしの `agent_changed` とし、現行Codexの要求はCodexの記録を返した。会話に関係するサーバー試験9件が成功した。

### 修正候補の起動確認

コミット `2368dc4c` から変わった要求型・会話の実通信に絞り、別作業ツリーの配布版で再検証した。

```text
HEAD is now at 2368dc4c fix(conversation): bind page requests to the reported engine
smoke: 20261120-native-agent-conversation
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-protocol --features json
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib conversation -- --test-threads=4
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 927 filtered out; finished in 4.33s
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo build --release --offline --locked -p sodashitsu-server --bin soda -p sodactl --bin sodactl
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_agent_conversation.py target/release/soda target/release/sodactl
ok isolated OpenSSH: A and B records, stale scope closed before body, fresh B context
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && git diff --exit-code HEAD
smoke: pass (exit 0, 6 本)
```
