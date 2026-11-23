# テスト結果 · 同条件でLinuxのSodashitsuのアイドル資源を比較する

## 最初の正式試行で見つかった補助接続の期限

候補 `deae3eb5` は短縮試験の全6条件を通過した。しかし60秒待機と180サンプルを採取するRustの1ペイン試行では、採取後に寸法確認用WSが終了していた。Node版の1試行とこのRust試行を別に保存し、残りの試行は中断した。これらの採取値は正式比較へ入れない。

```text
round 1, 1 pane(s), reference: sampled
round 1, 1 pane(s), candidate: restore: AssertionError
```

同じ外部固定バイナリと元の起動アダプターで、64秒を超えて補助WSを開いた後の再確認が失敗した。Rustサーバーの管理WSは受信が60秒無いと閉じる。

```text
Traceback (most recent call last):
  File "/tmp/soda-paired-idle.d4lC82sX/observe-owner.py", line 14, in <module>
    with observed_tab(binary, 1, settings, paired=True):
  File "/usr/lib/python3.12/contextlib.py", line 144, in __exit__
    next(self.gen)
  File "/tmp/soda-paired-idle.d4lC82sX/worktree/tools/perf/linux_tab_idle.py", line 88, in observed_tab
    assert setup.request(61, "ping")["result"] == {"pong": True}
           ^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/soda-paired-idle.d4lC82sX/worktree/scripts/native_ws.py", line 95, in request
    event=self.event()
          ^^^^^^^^^^^^
  File "/tmp/soda-paired-idle.d4lC82sX/worktree/scripts/native_ws.py", line 75, in event
    opcode,data=self.frame();assert opcode==1
                                    ^^^^^^^^^
AssertionError
```

両版の寸法確認用WSに同じ20秒間隔のWebSocket Pingを加えた。Rust側はPongを同じ接続から受け、採取後も補助WSの生存と端末寸法・runを照合する。採取用以外の既存の短時間校正ではこの設定を使わない。
