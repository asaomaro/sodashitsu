# 検証結果

## T1 · 予約コア

`cargo test --offline --locked -p sodashitsu-schedules` の24件が全て成功した。16KiBの多バイト本文と上限+1、改行とタブ、入れ子のペーストマーカーと空、制御文字を確認した。配送不明はエージェントの履歴だけに保存でき、再起動で同じIDと結果を保持する。

初期実装はマーカーだけの管理入力を受理し、最初のテストが失敗した。マーカーを保存文書でも除去していた時点の負対照は、不正な予約本文を拒否する判定で失敗した。

```text
test definition::tests::agent_schedule_validates_the_text_left_after_nested_paste_markers ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 21 filtered out
/jobs/0/draft/action/text
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 23 filtered out
```

## T2 · 追跡付きの二部入力

`cargo test --offline --locked -p sodashitsu-pty --features process` はライブラリ40件と実Linux相互作用6件が成功した。実PTYで16,384バイトの多バイト本文とマーカー、別に読んだEnterを照合し、子自身の時計で間隔を検査した。通常入力の8,192バイト上限と、片方だけのキュー投入、追跡付き上限+1を確認した。既存の直接実PTY試験での撤回・部分結果も成功した。`cargo check -p sodashitsu-server --tests` を通した。

キューの入口に通常入力の上限を使わせた負対照では、16KiB本文が `TooLarge` になった。実際の二部入力の間隔だけをゼロにする負対照では、次の失敗が得られた。

```text
physical delay: 1.203115ms
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 39 filtered out
```

## T3 · 公式会話、実PTY、保存済みの送信権限

実際の公式報告ソケットと前面プロセスを使った実PTY試験が成功した。保護画面、貼り付けモード無しの改行とタブ、別runの観測、通常RESTの報告読み取り、既存の観測2枠が使用中の場合を各経路で拒否した。会話変更で旧予約の待機を終了し、次の予約は新会話を選んだ。本文を受領した後のContinuedはEnterを止め、同じ予約の権限では後の待機世代にも書けなかった。

会話世代の終了通知だけを外すと会話更新後の1秒待機がElapsedとなった。一度だけ使う判定を外すと後の世代への同じ権限の二度目の入力受付に成功し、拒否の検査が失敗した。どちらの負対照も復元した。関連する既存のwork bindingの3件、実Codexの空欄と本文後の失効、および遠隔の追加入力が成功した。

```text
thread 'runtime::panes::hub::prompt_input::scheduled::tests::scheduled_current_agent_scope_requires_the_original_run_and_empty_foreground' (3818422) panicked at crates/server/src/runtime/panes/prompt_input/scheduled_tests.rs:233:10:
called `Result::unwrap()` on an `Err` value: Elapsed(())
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 893 filtered out; finished in 1.08s
```

```text
thread 'runtime::panes::hub::prompt_input::scheduled::tests::scheduled_current_agent_scope_requires_the_original_run_and_empty_foreground' (3820120) panicked at crates/server/src/runtime/panes/prompt_input/scheduled_tests.rs:307:5:
assertion failed: matches!(fixture.panes().submit_scheduled_prompt(partial.clone(),
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 893 filtered out; finished in 3.04s
```

## T4 · 通常管理、確定保存、共有枠と実端末

`cargo test --offline --locked -p sodashitsu-server --lib schedule -- --test-threads=4` は23件が成功した。通常RESTで存在しないペイン、報告なし、失効Cookie、保存失敗を検証した。保存の開始を止めた状態で一覧のrevisionと履歴が不変、実PTYがゼロバイトとなり、保存の解放後に同じ割当IDで実PTYの本文とEnterを一回観測した。実PTYに16 KiBの多バイト本文と両マーカーとEnterを観測し、+1バイトはHTTP 413、物理観測枠が空かない期限切れは中断・ゼロバイトとなった。三つのコマンドと一つの指示が枠を使う間は五件目がHTTP 409、自動は待機し、枠の解放で進んだ。登録者がログアウトした後の指示を別の実行IDで実PTYに一度送った。公式Continuedの後にEnterを止めた実行は、本文を受け取った同じIDで配送不明となった。

保存前に公開する負対照では、保存が止まっている間に実行中の行が見えた。

```text
thread 'runtime::schedules::agent_tests::schedule_agent_rest_delivers_only_after_the_run_commit_and_records_partial' (3849500) panicked at crates/server/src/runtime/schedules/agent_tests.rs:116:5:
assertion `left == right` failed
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 897 filtered out; finished in 0.10s
```

Sourceの公開中を失効と扱った実装では、公開を保持している間に実行が終了した。修正後は公開中に書かず、同じ対象・同じ予約実行IDで公開後に送信できた。

```text
thread 'runtime::schedules::agent_tests::schedule_agent_waits_for_an_unrelated_source_publication' (3857220) panicked at crates/server/src/runtime/schedules/agent_tests.rs:344:5:
assertion `left == right` failed
  left: String("finished")
 right: "running"
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 898 filtered out; finished in 0.57s
```

## T5 · 前面グループの有界観測

通常の24 CPU割当で、公式Stop後にも実Codexが観測結果unknownになり、予約が配送されない試行があった。同じ条件の計測で各ペインの私有プロセス群はNode 11、Codex 51、他の子とsodactlが各1の計64スレッドに達した。観測をその場で絞った比較の4 CPUでは、同じ公式報告から両SDKの実Codexに予定本文が届いた。上限128へ変更して、CPU割当を変更せずに配布で再確認する。

`cargo test --offline --locked -p sodashitsu-pty --features process` のライブラリ41件と実相互作用6件が成功した。96スレッドの実グループの観測に成功し、129スレッドはLimitで拒否した。新しい正例を元の64でビルドして試すとLimitで失敗した。

```text
thread 'linux::observation::tests::observation_covers_a_current_threaded_agent_group' (3881697) panicked at crates/pty/src/linux/observation/tests.rs:448:25:
called `Result::unwrap()` on an `Err` value: Limit
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 40 filtered out; finished in 0.03s
```

## T6 · 隔離したLinux配布版

変更後の配布版を別worktreeから起動し、24 CPUの通常割当で両エンジンを検証した。専用HOMEとループバックのモデルを使用した。実Claude Codeと実Codexそれぞれで、Rust SDK入口から起動したペインの手動を1件、Node SDK入口から起動したペインの自動間隔を1件実行した。元のCookieは自動時刻の前に失効させ、新しい通常ログインで履歴を確認した。四件とも公式会話、ペインのrun、予約実行IDを照合し、予定のUTF-8本文だけが各モデルへ一回届いた。間隔の次回は設定時刻からの分間隔に従って残った。

隔離PTYで停止の前に本文を受領し、停止でEnterが送られず配送不明となった。停止前の実行中チェックポイントを別サーバーの再起動に渡すと旧IDは中断となった。新しい同じペインのrunは自動時刻まではゼロバイトで、自動時刻に異なる予約実行IDの本文とEnterを一度だけ受領した。

`./scripts/smoke --schedule-agent-runtime` は実CLIを使う検証として明示的に実行する。通常の `--schedule-runtime` でも予約・下位の実PTY試験を実行できる。

```json
{"restored_without_replay": "f3d14f76-c5f7-43e2-aa10-f24463015760", "next_schedule_delivery": "10a88cd0-38fc-421a-9edc-9e92cafc2dfd"}
```

```json
{"engine": "codex", "sdk": "rust", "schedule_run_id": "554c2d27-2beb-4138-b966-70418d007852", "action": "manual", "original_pane_run": true, "exact_model_input_once": true}
{"engine": "codex", "sdk": "node", "schedule_run_id": "bd11fa50-e9cb-4443-b71a-a66862be70f1", "action": "auto-after-logout", "original_pane_run": true, "exact_model_input_once": true}
```

```json
{"engine": "claude", "sdk": "rust", "schedule_run_id": "e045d987-93bb-42b2-8365-79f34d50817b", "action": "manual", "original_pane_run": true, "exact_model_input_once": true}
{"engine": "claude", "sdk": "node", "schedule_run_id": "52526cc4-eec5-4bbc-a2c9-8c436020b5cc", "action": "auto-after-logout", "original_pane_run": true, "exact_model_input_once": true}
```
