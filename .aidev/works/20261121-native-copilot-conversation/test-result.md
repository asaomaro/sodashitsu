# 検証 · GitHub Copilot CLIの現在の会話

## T1の報告と型の確認

独立点検の修正反映後に、プロトコル、記録クレートと配布CLIのテスト257件、実ペインの報告に関わるサーバーテスト92件が通過した。サーバーのignored 5件は別の隔離サーバー起動用。Copilotの2つのIDキー、同値と競合、UUIDの表記、同じ実行での会話切替、旧runの資格の拒否と新runの報告を確認した。

```text
test agent_hook::linux::tests::copilot_start_uses_either_official_uuid_field_and_discards_other_fields ... ok
test agent_report::tests::copilot_start_changes_the_report_without_granting_input_waiting ... ok
test agent_conversation::tests::copilot_conversation_uses_the_exact_uuid_reported_in_the_pane ... ok
test runtime::panes::hub::topology::tests::reports::copilot_start_belongs_to_the_reporting_run_and_replaces_its_current_session ... ok
test result: ok. 92 passed; 0 failed; 5 ignored; 0 measured; 907 filtered out; finished in 16.91s
```

## T2の旧カーソルに対する回帰の再現

正常な記録からcursorを採り、同名の別inodeに会話IDの異なる開始行を置いた。未修正の有界読取りではカーソル無し・ありの両方が記録無しになった。カーソル付きで変更を期待する試験が失敗した。

```text
test source::conversation::copilot_tests::copilot_will_not_follow_links_or_read_replacements_with_a_stale_snapshot ... FAILED
assertion `left == right` failed
  left: None
 right: Some(ConditionChanged)
```

修正後のプロトコルと記録テスト151件が通過した。100件と1件のページ、改行位置、各時刻と役割、両方の子イベント、途中行、時刻と本文の上限、リンクを確認した。置換記録のoffset境界を同じにした試験でも、以前の処理順では失敗、修正後は同じ要求に `ConditionChanged` を返した。

```text
test result: ok. 62 passed; 0 failed; 0 ignored
test result: ok. 75 passed; 0 failed; 0 ignored
test result: ok. 5 passed; 0 failed; 0 ignored
test result: ok. 9 passed; 0 failed; 0 ignored
test source::conversation::copilot_tests::copilot_will_not_follow_links_or_read_replacements_with_a_stale_snapshot ... ok
```

## T3の実ペイン・WebSocket・OpenSSH

通常ログインの実ペインで3入力を順に会話A、B、Aへ切り替えた。非UUIDと二値衝突の後もAが保持された。実行を交代し、旧ペイン資格と旧会話を拒否。通常の100件と1件を実バイト位置で比較した。Aの上書きルートとBの既定ルートで同じUUIDの異なる本文を返し、実SSHの物理切断後は旧scopeを拒否した。転送の書き出しを返さず、予約による担当入力の準備が失敗しPTYに文字列が届かなかった。

WS試験は本文エンコード後に報告を変更して、元結果無しの `agent_changed` を確認した。別IDの記録への置換後、旧cursorは `agent_changed`、cursor無しは `agent_not_found`。報告の種類をCodexと偽った既存の転送開始も拒否した。

```text
ok Copilot local: both official keys, exact 101-message checkpoints, export and PTY input refused
ok Copilot run change: old credential and old session denied, fresh record returned
ok Copilot OpenSSH: same UUID in A and B, two real connections, retired scope refused
test runtime::panes::hub::topology::tests::reports::conversation_ws::copilot_conversation_rechecks_the_report_after_encoding_and_binds_cursor_to_file ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 1003 filtered out
```

Crossの修正後は、Bが旧WSの本文を準備したところで実中継を止めて物理切断した。切断を外した対照試験は旧WSで該当IDの本文を受けて失敗した。同じ配布経路で切断を戻すと本文応答が来ないまま既存WSが終わり、旧スコープへの新規接続も拒否した。新しい実接続ではBの本文を再度取得した。

```text
assert opcode == 1 and json.loads(raw).get('id') != missing_id
AssertionError
ok Copilot OpenSSH: same UUID in A and B, pending body stopped, retired scope refused
```

## 外部worktreeでの初回試行

配布候補 `609e30af` で今回の3つの実プロセス確認と、既存のサーバー試験992件、Claude Code・Codexの報告・入力待機が通過した。既存のブリッジ単独試験が宣言の末尾にある `pane-questions-v1` を期待していなかったため停止した。作業前の `629befdf` も同じ固定表と古い期待値を持つ。今回のコードはブリッジの宣言や実行経路に変更を加えていない。

```text
test result: ok. 992 passed; 0 failed; 13 ignored; 0 measured; 0 filtered out; finished in 218.05s
native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart
native input activity smoke passed: real CLI in owned PTYs, Claude waiting and both resume events, private wire and stale run denial
File "scripts/native_bridge_fixture.py", line 41, in __init__
    assert self.hello['capabilities'] == [
AssertionError
smoke: fail (exit 1, 7 本)
```

固定のcapabilities一覧に、以前から実際に宣言している7番目を足した。同じリリース実体でブリッジの独立試験が通った。修正は試験の期待値だけなので、992件のサーバー試験は初回の結果を採用し、外部worktreeでは配布バイナリを使う変更対象と実ブリッジの各試験を再実行する。

## 外部worktreeの再試行

配布候補 `f509da78` で8コマンド全てが通過した。初回の同一製品コードで実行したRustテストと重複を除き1218件。初回はサーバー単体の13件がignored。Copilotの実CLI、現在の100件と1件、同じUUIDのAとB、旧資格、実SSHの旧WSで本文が来ないことを確認した。Claude CodeとCodexの開始・入力と、既存の会話・引き継ぎ経路も確認した。外部worktreeは試験前後で追跡差分が無い。

```text
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-copilot-conversation
ok Copilot local: both official keys, exact 101-message checkpoints, export and PTY input refused
ok Copilot run change: old credential and old session denied, fresh record returned
ok Copilot OpenSSH: same UUID in A and B, pending body stopped, retired scope refused
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_pane_invocation.py target/release/soda target/release/sodactl --agent-reports
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart
native input activity smoke passed: real CLI in owned PTYs, Claude waiting and both resume events, private wire and stale run denial
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_machine_bridge.py target/release/soda
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_agent_conversation.py target/release/soda target/release/sodactl
ok isolated OpenSSH: A and B records, stale scope closed before body, fresh B context
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-handoff
ok handoff CLI: Claude and Codex bytes, ordered memories, cwd, fixed argv and existing history
ok handoff CLI: archive-only result with the verified receipt and no native history
ok handoff CLI: A report changed before the export reply; B received no upload
ok handoff CLI: disconnect-before; archive=0, history=0, no replay
ok handoff CLI: archive-reply; archive=1, history=0, no replay
ok handoff CLI: install-reply; archive=1, history=1, no replay
ok handoff CLI: project-change; archive=0, history=0, no replay
ok handoff CLI: project-instance-change; archive=1, history=0, no replay
ok handoff CLI: source-change; archive=0, history=0, no replay
ok handoff CLI: source-run; archive=0, history=0, no replay
ok handoff CLI: connection-change; archive=0, history=0, no replay
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-operator-ready-screen
{"engine": "codex", "sdk": "node", "actual_initial_model_input": true}
{"engine": "codex", "sdk": "rust", "actual_initial_model_input": true}
{"engine": "codex", "sdk": "rust", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
{"engine": "codex", "sdk": "node", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
{"engine": "claude", "sdk": "rust", "actual_initial_model_input": true}
{"engine": "claude", "sdk": "node", "actual_initial_model_input": true}
{"engine": "claude", "sdk": "rust", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
{"engine": "claude", "sdk": "node", "actual_idle_screen": true, "typed_draft_suppresses_idle": true, "waiting_report": "unreported"}
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 8 本)
```

## 検証範囲

Copilotの開始イベントと記録は固定版の形式を隔離ペインで再現した。Copilotの実アカウントやモデルへの接続を使った発火は未検証。試験はLinuxの実PTY・実OpenSSHと、同一マシン内の隔離サーバーに限定した。表示画面、Copilotの利用量、子エージェントの別記録は後続工程。
