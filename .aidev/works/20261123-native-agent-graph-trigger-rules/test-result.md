# 検証 · ローカル連携の発火判定

固定作業ツリーは `1160e161`。現在のローカル線の保存モデルを使うRustの判定と送信候補の組立てを検証した。通常のDomain試験78件は、単体35件、公開型を使う結合41件、コンパイル失敗を確認するdoc試験2件。うちこの作業で追加した発火・文面・保存設定の結合は31件だった。Domainのフォーマットと製品ライブラリのClippyも通過した。

## 判定

- AC1。初回は基準を取り、同じ担当の5→4→5で効果0件。その後の増加と、新しい担当での増加はそれぞれ1回。送り元の一時不在後も同じ担当の最大番号を保ち、別runの初回は基準にした。
- AC2。初回の承認は見送り、承認回の切替で旧候補を破棄した。単調時刻で999msは未発火、1秒のTickと送り先の1秒目の観測はそれぞれ1回。現行文書の代理通知・返答委任を別の候補として返した。
- AC3。同じ送り先が後で作業中から承認待ちになるだけなら期限を維持し、新しい完了が来た場合は固定元と同じ順序で旧候補を終えた。待機29分59.999秒は送信候補、30分は期限切れ。別run、入れ替わったエージェント、不在、埋まった上限、全体と個別の停止、明示取消、発火方針の変更を区別した。該当する現行文書を永続バイトから読み、停止の正式な操作で判定が変わることも確認した。
- AC4。選んだ末尾を行数で切り、画面と設定文の制御文字を除いた。行をまたぐOSC/DCS/CSI、CSIに混じったC0、非OSCのBEL、明示的な中断を確認した。8KiBの設定文を検証する既存ドメイン規則と、各箇所256KiB・送信全体最大1MiB、呼出し側の小さい上限、固定本文の超過と空文面のエラー、複数挿入、UTF-8、省略数を確認した。

## 修正前の負の対照

独立チェックアウトで8か所の退行条件を再現し、該当の8試験が実行中のアサーションで失敗した。元の2ファイルと比較し、一致した状態へ戻した。

```text
$ cargo test --locked -p sodashitsu-domain --lib graph_links::trigger::tests::completion_baseline_never_rewinds_or_replays_on_first_or_replacement -- --exact
assertion `left == right` failed
  left: Some(Prepare(Candidate { link: LinkIdentity { id: 00000000-0000-0000-0000-000000000001, from: 00000000-0000-0000-0000-000000000002, to: 00000000-0000-0000-0000-000000000003 }, source: Actor { run_id: 00000000-0000-0000-0000-00000000000a, agent_id: 00000000-0000-0000-0000-00000000000b }, target: Actor { run_id: 00000000-0000-0000-0000-00000000000c, agent_id: 00000000-0000-0000-0000-00000000000d }, cause: Completed(5), action: Trigger }))
 right: None
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 34 filtered out; finished in 0.00s
Negative control exit: 101
$ cargo test --locked -p sodashitsu-domain --lib graph_links::trigger::tests::closure_reports_a_cancelled_wait_without_leaving_a_live_state -- --exact
assertion `left == right` failed
  left: None
 right: Some(Skipped(Cancelled))
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 34 filtered out; finished in 0.00s
Negative control exit: 101
$ cargo test --locked -p sodashitsu-domain --lib graph_links::trigger::tests::target_observation_at_the_hold_boundary_uses_the_arriving_state_once -- --exact
assertion `left == right` failed
  left: None
 right: Some(Prepare(Candidate { link: LinkIdentity { id: 00000000-0000-0000-0000-000000000001, from: 00000000-0000-0000-0000-000000000002, to: 00000000-0000-0000-0000-000000000003 }, source: Actor { run_id: 00000000-0000-0000-0000-00000000000a, agent_id: 00000000-0000-0000-0000-00000000000b }, target: Actor { run_id: 00000000-0000-0000-0000-00000000000c, agent_id: 00000000-0000-0000-0000-00000000000d }, cause: Approval(1), action: Trigger }))
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 34 filtered out; finished in 0.00s
Negative control exit: 101
$ cargo test --locked -p sodashitsu-domain --lib graph_links::message::tests::sequences_can_cross_rows_and_bell_only_closes_osc -- --exact
assertion `left == right` failed
  left: Ok("visible\nsecret after bell後ろ")
 right: Ok("visible 後ろ")
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 34 filtered out; finished in 0.00s
Negative control exit: 101
$ cargo test --locked -p sodashitsu-domain --lib graph_links::message::tests::removing_controls_from_the_body_cannot_make_an_output_slot -- --exact
assertion `left == right` failed
  left: Ok("記号 末尾")
 right: Ok("記号 {output}\n\n末尾")
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 34 filtered out; finished in 0.00s
Negative control exit: 101
$ cargo test --locked -p sodashitsu-domain --lib graph_links::message::tests::a_long_line_and_whitespace_keep_only_the_bounded_suffix -- --exact
assertion `left == right` failed
  left: 786442
 right: 11
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 34 filtered out; finished in 0.10s
Negative control exit: 101
$ cargo test --locked -p sodashitsu-domain --lib graph_links::message::tests::an_escape_opened_before_the_selected_tail_does_not_leak_into_it -- --exact
assertion `left == right` failed
  left: Ok("secret end見える結果")
 right: Ok("見える結果")
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 34 filtered out; finished in 0.00s
Negative control exit: 101
$ cargo test --locked -p sodashitsu-domain --lib graph_links::message::tests::csi_continues_across_formatting_and_stops_on_explicit_cancellation -- --exact
assertion `left == right` failed
  left: Ok("前\n\t31m後")
 right: Ok("前後")
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 34 filtered out; finished in 0.00s
Negative control exit: 101
Exact sources restored.
```

## 独立起動確認

別のビルド先を使う固定Gitチェックアウトで通常のDomain試験を実行した。この作業の入口はRustの純粋なライブラリなので、新しいコマンドやサーバー起動は加えていない。設定は元のバイトへ復元した。

```text
$ ./scripts/aidev smoke 20261123-native-agent-graph-trigger-rules
smoke: 20261123-native-agent-graph-trigger-rules
test result: ok. 35 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.17s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
smoke: pass (exit 0)
```

全生ログ・差分と試験用のコマンドを保存した。 [検証記録](evidence/graph-trigger-rules-validation.tar.gz)

## 未検証の穴

本作業に環境都合のskipはない。現在のエージェント状態の継続観測から候補を作り、実PTYへの配送直前に再検証する経路、履歴・回数の保存、代理通知用の本文と実返答は後続で受け入れる。全ターゲットのClippyには変更前から存在するテストの `cloned_ref_to_slice_refs` がある。製品ライブラリのClippyは警告なし。
