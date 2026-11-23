# 検証 · 発火用の観測

固定製品差分 `e7e8e2f5`。通常のエージェント観測は59件成功。うち7件の新規単体は取得時刻を明示し、2件は隔離PTYを起動して現行Rustの前面・画面観測を使った。サーバーの `cargo check --locked -p sodashitsu-server` と担当観測crateのフォーマットを確認した。

## 判定

- AC1。隔離PTYで現在の `codex` 実ファイルを前面におき、同じPTYで実VTの観測をした。採用したrunと通常の担当UUIDが連携状態に含まれた。別PTYから採った実サンプルは変更エラーとなり連携状態が消えた。同じPIDで `claude` へ `exec` すると別の担当UUIDから基準を取った。
- AC2。2.999秒の作業中は未知、3秒ちょうどの空画面は完了0。その後の確実な作業中から空画面は1。未知、承認待ちの解消、初回と再描画に完了を作らない。同じ時刻と過去の時刻を拒否し、最後の採用から4.999秒は観測を返して5秒で失効した。同じ担当で再び観測しても完了番号を戻さず、失効をまたぐ完了を数えない。
- AC3。初回の承認は基準。後の作業中からの承認では番号1、不明では表示から消し、同じ画面に戻れば1、確実に解消した後の承認は2となった。実PTYのVT画面と単調時刻の単体の双方で確認した。
- AC4。既定と解除後は連携状態を持たず、通常の担当UUIDと生の根拠を読み取れた。同じ実プロセスで再有効化して新しい基準を確認。有効化より前に採取した実PTYの返事は通常の担当を保ち、連携状態には採用しなかった。既存の入力用プロセス像と期限の回帰も含む。

## 修正前の負の対照

独立作業ツリーで、失効時に番号と取得時刻を失う条件、曖昧な観測から確実なものへの継続、有効化前のサンプルを受け入れる条件を、それぞれ復元した。3件は期待した値をアサーションで検出。復元後は原本と比較した。

```text
$ cargo test --locked -p sodashitsu-agent-observation --lib tracker::timeline::tests::expiry_retains_capture_and_ordinal_watermarks_for_the_same_actor -- --exact
assertion `left == right` failed
  left: (0, None)
 right: (1, None)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 58 filtered out; finished in 0.00s
Negative control exit: 101
$ cargo test --locked -p sodashitsu-agent-observation --lib tracker::timeline::tests::working_idle_counts_but_ambiguous_blocked_and_repeated_idle_do_not -- --exact
assertion `left == right` failed
  left: 1
 right: 0
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 58 filtered out; finished in 0.00s
Negative control exit: 101
$ cargo test --locked -p sodashitsu-agent-observation --lib tracker::tests::graph_tracks_current_owned_frames_and_restarts_on_opt_in_and_exec -- --exact
assertion `left == right` failed
  left: Some(GraphState { run_id: af8f029e-bd06-45b7-9e42-5851fa09317b, agent_id: f750bfd9-d3e3-4be0-8389-df2c4f2a58e7, evidence: None, completed: 0, approval_round: None, captured_at: Instant { tv_sec: 827696, tv_nsec: 503710017 } })
 right: None
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 58 filtered out; finished in 0.01s
Negative control exit: 101
Exact observation source restored.
```

## 独立起動確認

同じコミットの別作業ツリーと独立targetから、実PTYを含む全件を通過。この仕事では観測ライブラリに内部の型を足しており、新しいコマンドや通信入口は設けていない。

```text
$ ./scripts/aidev smoke 20261123-native-agent-graph-observation
smoke: 20261123-native-agent-graph-observation
test result: ok. 59 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.88s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
smoke: pass (exit 0)
```

生の出力と修正前の差分を保存した。 [検証記録](evidence/graph-observation-validation.tar.gz)

## 未検証の穴

この範囲に環境によるskipはない。連携の設定から観測所有者へ有効化を伝え、受理した状態をRuntimeの発火判定へ使うサービスは後続。Windows・macOSの前面観測はこの実PTY確認の対象外。Clippyの厳密実行では変更していない既存の `detect.rs` のバイトスライスと `process.rs` の条件に警告があり、当該2種類を除いた担当観測crateの `--no-deps --lib -D warnings` は通過した。
