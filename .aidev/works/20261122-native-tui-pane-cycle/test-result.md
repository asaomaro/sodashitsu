# テスト結果 · Linux端末版のペイン巡回

## 受け入れ基準ごとの検証

- AC1。現行サーバーで三つの端末ペインを分割し、前後の折返しを実画面で観測した。別タブの端末は巡回に入らなかった。候補のHTTP応答を保留して隣に端末を挿入すると元の画面を復帰し、再操作で新しい隣のペインへ移った。
- AC2。旧入力の返信、切替先の初回確定、切替中に分割されたペーストを保留した。旧・新・別タブのPTYが読んだ実バイトと、管理WSの対象UUID・run・ACKの順序を照合した。
- AC3。最初の確定後に確認要求を保留し、実PTYを停止・再起動してから解放した。旧投影の描画・ACK・入力は出ず、元の同じrunに復帰した。確定後の切断、HTTP応答遅着後の削除、復帰先の初回確定保留、元も停止済みの経路と、別タブのPTYが稼働を続けることも確認した。
- AC-I1。外側の実画面で見出し、切替結果、理由と復帰を観測した。切替キーと終了キーが同時に届く場合と、確認の保留中に終了する場合で、属性と代替画面を復元した。

## 失敗の証跡

横断R1で候補の順序と旧run投影の二つの負対照が失敗した。横断R2では、最後のHTTP応答を保留したまま候補を停止・再起動し、旧runの描画とACKが発生した。負対照スクリプトは、誤った実画面とWSの両方を観測すると成功を返す。

```text
$ python3 scripts/smoke_terminal_cycle.py /tmp/soda-native-tui-cycle-cross-baseline/soda
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_cycle.py", line 255, in <module>
    main(str(Path(sys.argv[1]).resolve(strict=True)))
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_cycle.py", line 177, in main
    terminal.until(b"pane unavailable", before)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 334, in until
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'pane unavailable'
```

```text
$ python3 scripts/smoke_terminal_cycle.py /tmp/soda-native-tui-cycle-cross-baseline/soda
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_cycle.py", line 253, in <module>
    main(str(Path(sys.argv[1]).resolve(strict=True)))
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_cycle.py", line 181, in main
    terminal.until(b"pane unavailable", before)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 334, in until
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'pane unavailable'
```

```text
$ PYTHONPATH=scripts python3 /tmp/soda-native-tui-cycle-cross-status-baseline/smoke.py /tmp/soda-native-tui-cycle-cross-status-baseline/soda
old run C was painted and acknowledged after its final HTTP status became stale
```

## 起動確認

外部のdetached worktreeから固定候補 `c80cc681` を検証した。TUI単体40件、実サーバーの端末配信14件、配布バイナリの実PTYシナリオ3本が合格した。フォーマットと差分の検査を含む起動確認6コマンドが通過した。完全な出力は `/tmp/soda-native-tui-pane-cycle-fixed-c80cc681.log`。

```text
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && ./scripts/smoke --tui-pane-cycle
ok Linux pane cycling: local order, scoped input, late failures, recovery and terminal ownership
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && ./scripts/smoke --tui-terminal-input
ok Linux terminal input: scope, raw keys, paste, response backpressure, discard and restore
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && ./scripts/smoke --tui-terminal-view
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 6 本)
```

## 未検証の範囲

この受け入れはLinuxのローカル操作用一画面と同じタブ内の巡回に限る。IMEの実機、他OS、複数ペイン同時表示、接続障害後の一般的な自動再接続は親作業のT9.02で扱う。管理WSの実時間60秒の待機検証は前工程で実施済みで、今回の統合試験では従来どおり既定から除外した。
