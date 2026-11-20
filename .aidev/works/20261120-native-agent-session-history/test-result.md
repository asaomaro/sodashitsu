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

## T3

実WebSocketから200 UTF-16単位をエスケープした検索を送り、正しい上限と201単位の拒否を確認した。検索条件を変えても5秒未満は一覧を再利用し、5秒の経過後に新しい記録が見えた。途中のpingにも応答した。更新中の二件目を拒否し、利用状況HTTPと現在の会話WSと読取り枠を共有した。履歴ファイルのFDを開いてから接続を閉じ、取消通知後も実FDを解放するまで枠を保持した。解放後に同じ一覧を取得した。

書込み準備の後、同期受付から資格の確認だけを外すと、ログアウト済みの実WSへ保留した要求の返信が届いた。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib history_socket_closes_without_delivering_the_prepared_catalogue_after_logout
assertion `left != right` failed
  left: Number(1)
 right: 1
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 938 filtered out; finished in 0.05s
```

同期受付の確認を戻すと旧接続は本文なしで閉じた。新規3件と利用状況・現在の会話の回帰を含むサーバー試験82件が成功した。

## T4

通常ログインの実WSから、Claudeの `--resume ID` とCodexの `resume ID --cd PJ` を指定PJの別の実PTYに渡した。元ペインの出力観測を開始して既知の入力に対するエコーを得た後、再開の成功と保存後の拒否で元ペインの出力とrunが変わらないことを確認した。欠落は `agent_not_found`、起動プログラムの実行に失敗した場合は `agent_start_failed`。保存後の記録と作業先の差し替えでは `agent_changed` となり、追加済みのペインは起動しなかった。

元のWSで起動許可を確定した後に返信先のWSを閉じ、実処理を止めたまま二枠を占有した。三件目の再開は `capacity`、同じ枠を使う既存の担当起動HTTPは429の `work_busy` を返した。同じ画面の一覧も再開を保留中は拒否された。実処理を解除すると、各エンジンが一回ずつ起動し、再接続後の状態取得に同じペインとrunが載った。

記録の二回目の検査で同一性比較を外した負対照。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib resume_socket_checks_saved_pane_before_accepting_record_and_project_replacements
assertion `left == right` failed
  left: Null
 right: Object {"code": String("agent_changed")}
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 942 filtered out; finished in 0.05s
```

WSのCloseを受けた後、閉鎖フレームを送る前に止めた。修正前は実WSのリースがまだ残っている間に起動許可を通り、新しい実runが作られた。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib resume_socket_cannot_commit_while_its_close_frame_is_still_flushing
assertion failed: status(&f, &panes[1]).await["run_id"].is_null()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 943 filtered out; finished in 0.05s
```

WSの受信側が終了すると、通常のリースに加えて、その要求の起動許可を失効させる。許可をすでに確定した一件は既存の実起動所有処理が最後まで扱う。回帰修正後の実WS5件と既存の担当起動5件が成功した。

## T5

BのHTTP/WS運搬を独立に保ち、Bのログイン資格と接続リースが有効なまま、物理接続だけを失効させた。一覧の同期受付直前と、再開の実ファイル・PJ検査が終わった直後を別々に止めた。前者は一覧を返さず、後者は追加済みのペインに実runを作らない。Aの復路を選択中のスコープで失効する試験では、準備済みの一覧を旧画面に返さず、選び直したスコープで同じ一覧を取得した。対象のサーバー試験41件と通常WSの再開5件が成功した。

一覧ではBの同期送信から物理資格の検査を外した。再開ではBの起動許可から物理資格の検査を外し、最終返信の検査を残した。前者は一覧が漏れ、後者は返信が拒否されても実runが起動した。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib history_b_detach -- --test-threads=2
assertion `left == right` failed: {"id":1,"result":{"partial":false,"sessions":[{"cwd":null,"kind":"claude","session_id":"direct-b-history","title":"Only B's history","updated_at":1795217269433}]}}
  left: Null
 right: "authentication_required"
assertion failed: status["run_id"].is_null()
test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 945 filtered out; finished in 0.05s
```

実OpenSSH試験ではAとBで同じ会話IDを使い、履歴に入れた作業先、元ペインの場所、現在設定したPJをすべて分けた。実際の設定APIから保存したPJに、両方の新しいPTYが一回ずつ起動した。一覧は履歴に記録したディレクトリーを返した。相手の識別子による再開、旧SSHスコープの再接続は拒否された。Bの一覧を実中継で待機させた後にSSHを切ると旧応答は閉じ、Bを選び直すと一覧を取得した。

試験用のAの起動環境はSSHを隔離する既存関数がPATHを作り直し、最初は試験用CLIが見つからなかった。次に試験用Python CLI内の改行を修正した。実サーバーのコードは変更せず、PATHと試験用CLIを直して起動を確認した。

```text
$ python3 scripts/smoke_agent_history.py target/debug/soda
ok isolated OpenSSH: distinct history, actual A/B PTY argv, retired listing, current B list
```
