# 試験結果 · 実行中のペインから分割して起動した子の連携線

## 実PTYの待機経路

最初に、親子の保存中でも端末の入力とACKが進むことを調べた。内部へ直接保存を置いた候補は通常操作を別の待ちへ流す予約を取っていなかった。修正前の出力。

```text
thread 'runtime::ws::graph::tests::lineage_tests::auto_lineage_first_report_publishes_one_revision_without_stopping_live_input' (1382936) panicked at crates/server/src/runtime/ws/graph/tests/arrangement_tests.rs:57:6:
ordinary PTY input and its display must complete while arrangement is held: Elapsed(())
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 1323 filtered out; finished in 2.66s
```

既存の発行予約で先に通常入力の経路を切替え、連携線の3件と既存のGit worktreeの8件を実PTYと物理WSで確認した。

## 同じ配布CLIでの対照

実端末で実行資格を変えたときに新しい端末は作られなかった。通常管理で分割した別のペインは、最初のhookを送っても親子の線を作らなかった。連携記録を使わない旧固定版に同じスクリプトを使うと、子のhook後の確定改訂を受信できず失敗した。

```text
ok graph lineage: a management split and its first hook report did not add lines
ok graph lineage: an expired or foreign run claim did not create another terminal
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_graph_lineage.py", line 113, in <module>
    exercise(Path(directory), shlex.quote(str(Path(sys.argv[2]).resolve(strict=True))))
  File "/workspaces/sodashiitsu-rust/scripts/smoke_graph_lineage.py", line 97, in exercise
    while (packet := observer.event()).get("event") != "graph_settings_changed":
                     ^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/native_ws.py", line 75, in event
    opcode,data=self.frame();assert opcode==1
                ^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/native_ws.py", line 68, in frame
    header=self.exact(2);assert header[0]&0x80 and not header[1]&0x80
           ^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/native_ws.py", line 53, in exact
    part=self.socket.recv(count-len(result));assert part,'unexpected websocket EOF';result+=part
         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
TimeoutError: timed out
```

現在の配布候補では同じ3経路が通過した。

```text
ok graph lineage: a management split and its first hook report did not add lines
ok graph lineage: an expired or foreign run claim did not create another terminal
ok graph lineage: same-run CLI split and child hook published one confirmed revision
```
