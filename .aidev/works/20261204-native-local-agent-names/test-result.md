# 検証結果

正式受入は継続中。限定試験の詳細はtest.md。

## 失敗の証跡

### 正式v1（環境）

HEAD1b546452・固定pairでCLI一巡は成功。私有HOMEではuser siteを検索しないためTUI helperの既存paramiko依存を読み込めず、TUI本体/ブラウザは未実行。既存の検証用site-packagesをPYTHONPATHで明示し、同じ候補を再実行する。製品変更/依存インストールは不要。

```text
smoke: 20261204-native-local-agent-names
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --agent-names
ok agent names: named start, duplicate no input, aliases, expiry, stale UUID and stop release
Traceback (most recent call last):
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_agent_names.py", line 18, in <module>
    from smoke_terminal_agent_graph import DIMENSIONS, GRAPH, GRAPH_HELP
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_agent_graph.py", line 20, in <module>
    from smoke_terminal_cycle import edit
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_cycle.py", line 10, in <module>
    from smoke_terminal_input import (
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_input.py", line 14, in <module>
    from smoke_terminal_viewer import (
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_viewer.py", line 24, in <module>
    import smoke_machine_ssh as fixture
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_machine_ssh.py", line 12, in <module>
    import paramiko
ModuleNotFoundError: No module named 'paramiko'
smoke: fail (exit 1)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

### 正式v2（TUI fixture）

既存Python依存の参照を直しCLI再成功。TUIの名前を持つ完成フレーム待ちがtimeout。製品とfixtureの切り分けは未了。TTY生出力の保存を既存capture_failureに結線して限定調査する。

```text
smoke: 20261204-native-local-agent-names
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --agent-names
ok agent names: named start, duplicate no input, aliases, expiry, stale UUID and stop release
Traceback (most recent call last):
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_agent_names.py", line 92, in <module>
    main(str(Path(sys.argv[1]).resolve(strict=True)))
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_agent_names.py", line 79, in main
    end = frame_with_name(offset, True)
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_agent_names.py", line 72, in frame_with_name
    end = terminal.until(GRAPH_HELP, cursor, timeout=remaining)
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Enter window Tab select'
smoke: fail (exit 1)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

### TUI限定調査と修正

診断v1で既存capture_failureに接続しTTY生出力を保存。完成画面は通常端末のままで、Agent graph文字列は0回だった。最初のheaderはinput admission前に出るため、fixtureのCtrl+B aが早すぎた。私有cat PTYに無害なTUI_NAME_READYを有界送信し、実際のPTY出力を受けてからgraphを開くよう修正。製品は変更していない。診断v2で名前とローカル期限消去が成功。ログは `agent-names-tui-diagnostic-v1/v2.{json,log}`、失敗TTYは `.git/aidev-notification-fixtures/agent-names-primary/tui-diagnostic-v1-environment/artifacts/graph-agent-names-eq6qm72j.tty`。正式全体は同じpairで修正版をコミット後に再実行する。
