# 検証結果

Linuxローカルの命名機能について全5 ACを検証。限定試験の詳細はtest.md。最終独立レビューは別途実施する。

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

## 合格結果と範囲

- Rustは実行ログのcase名を集合化して48 unique PASS（T1 11、T2 CLI23、T2 server16の間の重複2を除外）。Web Vitest187 PASS、no-default protocol check、型/通常配布build/fmt check成功。
- 正式v3: committed HEAD172d1efc、外部worktree、実UID/私有HOME/tmp/state/loopback、固定pair、23.756秒 exit0。actual CLI・実TTY・served Vue DOM各1ケース成功。正式のgroup wrapperを別テストとして加算せず、合計238ケース（48+187+3）とする。
- 配布物識別は `.git/aidev-notification-fixtures/agent-names-primary/candidate/manifest.json`。Soda/CLIは最終Rust source、SodaはT1の現在web/distを埋め込み、browser fixtureがserved asset一致を確認。T3以降に製品Rust/Vueの変更なし。
- pnpmは外部worktreeの既存node_modules symlinkに対する事前installで警告を出したが、既存依存からPlaywrightが起動し1件PASS、smoke exit0。symlinkを保存し、tracked差分・固定pair・HEAD/config復元も確認した。依存更新は実施していない。

| AC | 検証した操作と証拠 |
|---|---|
| AC1 | protocol名形式・厳密shape、server設定/競合/no-op/解除、actual CLI rename、実Web観測/graphと実TTY表示。 |
| AC2 | actual5.3秒無観測から同像名回復、旧4UUID拒否、clear/stop解放、ownerの画像比較とrun cleanup、runtimeのみのContextで保存に混入しないことを一次/独立点検。 |
| AC3 | server named_start4件で事前競合/別engine/期限/切断/Bound後保持、CLI5件でunknownと既知bound/write保持。正式Bash・fakeCodexは重複無入力、初期名とready同UUIDを確認。 |
| AC4 | actual alias2件と既存prompt/monitor/keysで解決後ID固定、送信前/後の交代、認証・期限・不正応答を確認。UUID/prefixの既存対象解決を維持。 |
| AC5 | 下のcommitted外部smoke。CLIの実寿命操作、実TTYの有限表示、通常WSで実命名した配信Web DOM、手順を照合。 |

## 起動確認

```text
smoke: 20261204-native-local-agent-names
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --agent-names
ok agent names: named start, duplicate no input, aliases, expiry, stale UUID and stop release
ok actual TUI graph named agent and finite expiry
? Verifying lockfile against supply-chain policies (111 entries)...
Update available! 12.10.1 → 12.26.0.
Changelog: https://pnpm.io/v/12.26.0
To update, run: curl -fsSL https://get.pnpm.io/install.sh | sh -
✓ Lockfile passes supply-chain policies (111 entries in 957ms)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashitsu-local-work-smoke-
      dec04/web/node_modules": workspace hoist directory is not a real
      directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 1 test using 1 worker

[1/1] tests/agent-names-ui.spec.ts:22:1 › real named observation and graph expire and recover on manual refresh
  1 passed (5.1s)
smoke: pass (exit 0)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

## 未検証の穴・対象外

このworkのLinuxローカル受入にskipはない。実モデル/実アカウント、SSH、Windows/macOS、旧形式移行、通常観測の推定精度の拡張は今回の範囲に含めない。全プロセス走査や背景poll追加はしていない。TTL/不明中は名前を現在と表示せず、新操作のfresh同像確認だけを許す。個別commandとOS子プロセスの因果は元の起動契約のまま扱わない。
